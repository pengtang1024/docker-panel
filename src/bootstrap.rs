//! 后台任务启动：stats 采样 interval + 首屏数据加载 + 系统主题热切换监听

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use slint::ComponentHandle;

use crate::docker::{
    attach_container_refs, container_sizes, inspect_container, list_containers, list_networks,
    list_volumes, volume_sizes, with_timeout,
};
use crate::models::Msg;
use crate::slint_gen::MainWindow;
use crate::stale::{StaleTracker, DISK_STALE_ROUNDS, STATS_STALE_ROUNDS};
use crate::ui_state::{SharedState, DISK_USAGE_INTERVAL};

/// 6s stats 采样：对所有运行中容器并发 docker.stats()，双采样 CPU% 在 consumer 侧计算
///
/// ⚠️ 首轮**不**跳过：启动即采一轮，容器列表尚未到达时 ids 为空 → 空轮次无副作用。
/// 真正的首次有效采样由 `spawn_initial_load` 在拿到容器列表后立刻补一轮（见该函数）。
/// 周期固定 6s、整轮一次投递。CPU% / 内存靠「两次采样求差」，所以数字最多滞后 6s；
/// 更快的周期试过（2s）会按周期数成倍放大重绘成本，拆片投递同样乘成本，实测数据见
/// `AGENTS.md` #34：6s 单批 0.19% → 2s 单批 0.52% → 2s 拆 8 片 2.3%。
const STATS_INTERVAL: std::time::Duration = std::time::Duration::from_secs(6);

pub fn spawn_stats_interval(state: &SharedState) {
    let state_s = state.clone();
    let (rt_h, generation, my_gen) = {
        let Ok(s) = state_s.lock() else {
            crate::lock::poison("bootstrap");
            return;
        };
        (
            s.rt.handle().clone(),
            s.host_generation.clone(),
            s.host_generation.load(Ordering::Acquire),
        )
    };
    rt_h.spawn(async move {
        let mut tick = tokio::time::interval(STATS_INTERVAL);
        let mut stale = StaleTracker::new(STATS_STALE_ROUNDS);
        loop {
            tick.tick().await;
            if generation.load(Ordering::Acquire) != my_gen {
                break;
            }
            let (tx, ids): (_, Vec<String>) = {
                let Ok(s) = state_s.lock() else {
                    crate::lock::poison("bootstrap");
                    continue;
                };
                if s.shutdown.load(Ordering::Relaxed) {
                    break;
                }
                (
                    s.tx.clone(),
                    s.containers
                        .iter()
                        .filter(|c| c.is_running())
                        .map(|c| c.id.clone())
                        .collect(),
                )
            };
            // 整轮一次投递：一次 apply 有约 6ms 固定重绘成本，把一轮拆成多片投递只会
            // 把重绘次数按片数乘上去（实测 6s 单批 0.19% / 2s 单批 0.52% /
            // 2s 八片 2.3%），既不提高单行新鲜度也更费 CPU。
            let batch = crate::docker::sample_all(&ids, true).await;
            if generation.load(Ordering::Acquire) != my_gen {
                break;
            }
            let got_sample = !batch.is_empty();
            if got_sample {
                let _ = tx.send(Msg::StatsBatch(batch));
            }
            // 没有运行中容器时本来就不该有样本 → 不算失败，顺带清掉过期提示
            if let Some(now_stale) = stale.observe(got_sample || ids.is_empty()) {
                let _ = tx.send(Msg::StatsStale(now_stale));
            }
        }
    });
}

/// 30s 磁盘占用采样：`/system/df` 要遍历卷目录 + 容器可写层，单独低频跑；
/// 首帧立即执行一次（否则卷体积列 / 台账磁盘列会空到第一个 30s 周期）
pub fn spawn_disk_usage_interval(state: &SharedState) {
    let state_s = state.clone();
    let (rt_h, generation, my_gen) = {
        let Ok(s) = state_s.lock() else {
            crate::lock::poison("bootstrap");
            return;
        };
        (
            s.rt.handle().clone(),
            s.host_generation.clone(),
            s.host_generation.load(Ordering::Acquire),
        )
    };
    rt_h.spawn(async move {
        let mut tick = tokio::time::interval(DISK_USAGE_INTERVAL);
        let mut stale = StaleTracker::new(DISK_STALE_ROUNDS);
        loop {
            tick.tick().await;
            if generation.load(Ordering::Acquire) != my_gen {
                break;
            }
            let tx = {
                let Ok(s) = state_s.lock() else {
                    crate::lock::poison("bootstrap");
                    continue;
                };
                if s.shutdown.load(Ordering::Relaxed) {
                    break;
                }
                s.tx.clone()
            };

            let (vols, conts) = futures::join!(
                with_timeout(volume_sizes()),
                with_timeout(container_sizes())
            );
            if generation.load(Ordering::Acquire) != my_gen {
                break;
            }
            let got_sample = vols.is_ok() && conts.is_ok();
            if let Ok(sizes) = vols {
                let _ = tx.send(Msg::VolumeSizes(sizes));
            }
            if let Ok(sizes) = conts {
                let _ = tx.send(Msg::ContainerSizes(sizes));
            }
            if let Some(now_stale) = stale.observe(got_sample) {
                let _ = tx.send(Msg::DiskStale(now_stale));
            }
        }
    });
}

/// 首屏：连接 Docker + 并发拉四类列表 + inspect 第一个容器填充详情面板
///
/// 列表拿到后**立刻补一轮 stats 采样**：否则首帧 CPU / 内存要等
/// 「6s interval + 首次双采样」共 12s 才有值（用户看到的是开机后近一分钟数据不准）。
/// 非流式 stats 自带 pre 帧 → 这一轮就能算出真实 CPU%。
pub fn spawn_initial_load(state: &SharedState) {
    let Ok(s) = state.lock() else {
        crate::lock::poison("bootstrap::spawn_initial_load");
        return;
    };
    let tx = s.tx.clone();
    let rt = s.rt.handle().clone();
    let generation = s.host_generation.clone();
    let my_gen = generation.load(Ordering::Acquire);
    drop(s);
    // 版本查询独立任务：慢/失败都不拖首屏列表（失败路径只显示占位符）
    let (tx_v, rt_v, gen_v) = (tx.clone(), rt.clone(), generation.clone());
    rt_v.spawn(async move {
        let res = with_timeout(crate::docker::version()).await;
        if gen_v.load(Ordering::Acquire) == my_gen {
            let _ = tx_v.send(Msg::DockerVersion(res));
        }
    });
    rt.spawn(async move {
        let _ = crate::docker::connect();
        // 首屏按「先容器、立刻上屏，再拉其余三路」的顺序走，理由有两个：
        // 1. 容器行是首屏最要紧的内容：`/containers/json` 只要约 34ms，
        //    而 `/images/json`（61 镜像）要 90–150ms——用 join! 等全到齐，
        //    容器行就被镜像拖到 181–209ms 才上屏；
        // 2. bollard 的 `Docker` 是共享的 `Arc<Transport>`，HTTP/1.1 keep-alive
        //    同一连接上的请求是**串行**的，谁先发谁先拿连接。反过来让镜像先发
        //    （例如四个 tokio task 各自 fire），容器行反而被拖到约 275ms。
        // 镜像的「被几个容器引用」需要容器列表：这里直接用刚拿到的 `shared`，
        // 不必为此再请求一次，也不必让容器行等镜像。
        let c_res = with_timeout(list_containers(true)).await;
        if generation.load(Ordering::Acquire) != my_gen {
            return;
        }
        let first_id = c_res
            .as_ref()
            .ok()
            .and_then(|list| list.first().map(|c| c.id.clone()));
        // 首屏立即采样所需的容器 id（只采运行中的）
        let stats_ids: Vec<String> = c_res
            .as_ref()
            .map(|list| {
                list.iter()
                    .filter(|c| c.is_running())
                    .map(|c| c.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        let shared = c_res.clone().unwrap_or_default();
        let _ = tx.send(Msg::Containers(c_res));

        let (i_raw, n_res, v_res) = futures::join!(
            with_timeout(crate::docker::list_images_raw()),
            with_timeout(list_networks()),
            with_timeout(list_volumes()),
        );
        if generation.load(Ordering::Acquire) != my_gen {
            return;
        }
        let i_res = i_raw.map(|mut imgs| {
            attach_container_refs(&mut imgs, &shared);
            imgs
        });
        let _ = tx.send(Msg::Images(i_res));
        let _ = tx.send(Msg::Networks(n_res));
        let _ = tx.send(Msg::Volumes(v_res));
        // 首屏立即采样：运行中容器的 CPU / 内存 / 网络这一轮就有值
        let batch = crate::docker::sample_all(&stats_ids, false).await;
        if generation.load(Ordering::Acquire) != my_gen {
            return;
        }
        if !batch.is_empty() {
            let _ = tx.send(Msg::StatsBatch(batch));
        }
        if let Some(id) = first_id {
            if let Ok(detail) = with_timeout(inspect_container(&id)).await {
                if generation.load(Ordering::Acquire) == my_gen {
                    let _ = tx.send(Msg::ContainerDetail(Ok(detail)));
                }
            }
        }
    });
}

// ===== 系统主题热切换监听 =====
//
// 双轨模式：
//  1. 事件驱动（零延迟，首选）：spawn `dconf watch /org/gnome/desktop/interface/` 子进程，
//     逐行读 stdout，发现 color-scheme / gtk-theme 变更就立即 detect + UI push。
//     GNOME/Mutter/Unity 等原生走 dconf 的桌面环境命中，毫秒级响应。
//  2. 5s 轮询（安全网）：dconf 不存在 / 子进程退出 / 检测失败时自动回退到 gsettings poll。
// 两条路径共享 push_if_changed 去重。

pub fn spawn_theme_monitor(ui: &MainWindow, state: &SharedState) -> std::thread::JoinHandle<()> {
    let weak = ui.as_weak();
    let state_s = state.clone();
    std::thread::Builder::new()
        .name("theme-monitor".into())
        .spawn(move || {
            let mut last: Option<bool> = None;

            // 公共闭包：一次锁同时查 shutdown + theme_mode，降低与 consumer 的锁竞争
            let mut check_state = |g: &std::sync::MutexGuard<'_, crate::ui_state::AppState>| {
                (g.shutdown.load(Ordering::Relaxed), g.theme != 0)
            };

            // 公共闭包：检测 → 去重 → invoke
            let mut push_if_changed = |last: &mut Option<bool>, weak: &slint::Weak<MainWindow>| {
                match crate::theme::detect_system_dark() {
                    None => {} // 检测失败（gsettings 挂了）→ 保留上次值不动
                    Some(detected) => {
                        if *last == Some(detected) {
                            return;
                        }
                        *last = Some(detected);
                        let w = weak.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = w.upgrade() {
                                ui.set_system_dark(detected);
                            }
                        });
                    }
                }
            };

            // ===== 轨 1：dconf watch 事件驱动 =====
            if let Some(mut child) = try_spawn_dconf_watch() {
                let Some(stdout) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    return poll_loop(
                        &state_s,
                        &weak,
                        &mut last,
                        &mut check_state,
                        &mut push_if_changed,
                    );
                };
                // ⚠️ 读操作必须放独立线程：本线程若阻塞在 reader.next()，
                // 关窗时 join 会一直等不到 shutdown（表现为进程卡死）。
                let (line_tx, line_rx) = mpsc::channel();
                let _ = std::thread::Builder::new()
                    .name("dconf-reader".into())
                    .spawn(move || {
                        for line in BufReader::new(stdout).lines() {
                            match line {
                                Ok(l) => {
                                    if line_tx.send(Ok(l)).is_err() {
                                        break;
                                    }
                                }
                                Err(e) => {
                                    let _ = line_tx.send(Err(e));
                                    break;
                                }
                            }
                        }
                    });
                loop {
                    let (shutdown, skip) =
                        state_s.lock().map(|g| check_state(&g)).unwrap_or_else(|_| {
                            crate::lock::poison("bootstrap::theme_monitor");
                            (false, true)
                        });
                    if shutdown {
                        let _ = child.kill();
                        let _ = child.wait();
                        return;
                    }
                    if skip {
                        // manual 模式：让 dconf 子进程保持运行以便切回 auto 时仍可消费，
                        // 同时每 200ms 重新检查 shutdown。
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    }

                    // auto 模式：最多等 200ms（dconf 事件通常毫秒级到达），
                    // 超时后回到循环顶部检查 shutdown。
                    match line_rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(Ok(line)) => {
                            if line.contains("color-scheme") || line.contains("gtk-theme") {
                                push_if_changed(&mut last, &weak);
                            }
                            // 其他键（font-name / icon-theme 等）忽略
                        }
                        Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            // 子进程退出了（dconf 服务重启、权限问题等）→ fallback
                            let _ = child.kill();
                            let _ = child.wait();
                            eprintln!(
                                "[theme-monitor] dconf watch exited, falling back to 5s poll"
                            );
                            return poll_loop(
                                &state_s,
                                &weak,
                                &mut last,
                                &mut check_state,
                                &mut push_if_changed,
                            );
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
            }

            // ===== 轨 2：5s gsettings 轮询安全网 =====
            poll_loop(
                &state_s,
                &weak,
                &mut last,
                &mut check_state,
                &mut push_if_changed,
            )
        })
        .expect("spawn theme-monitor thread")
}

/// 尝试 spawn `dconf watch /org/gnome/desktop/interface/`；
/// 命令不存在（KDE/Sway 等无 GNOME 栈）或立即退出时返回 None。
fn try_spawn_dconf_watch() -> Option<Child> {
    let mut child = Command::new("dconf")
        .args(["watch", "/org/gnome/desktop/interface/"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    // 给 dconf 200ms 启动时间；如果它立即退出 → 这条路走不通
    std::thread::sleep(Duration::from_millis(200));
    match child.try_wait() {
        Ok(Some(_)) => None,
        Ok(None) => Some(child),
        Err(_) => None,
    }
}

/// 5s gsettings 轮询安全网。dconf 不可用或意外退出时进入此 loop。
fn poll_loop<F1, F2>(
    state_s: &SharedState,
    weak: &slint::Weak<MainWindow>,
    last: &mut Option<bool>,
    mut check_state: F1,
    mut push_if_changed: F2,
) where
    F1: FnMut(&std::sync::MutexGuard<'_, crate::ui_state::AppState>) -> (bool, bool),
    F2: FnMut(&mut Option<bool>, &slint::Weak<MainWindow>),
{
    let mut since_check = Duration::ZERO;
    loop {
        // 200ms 醒一次只为及时响应 shutdown；gsettings 仍然每 5s 才探测一次
        std::thread::sleep(Duration::from_millis(200));
        since_check += Duration::from_millis(200);

        let (shutdown, skip) = state_s.lock().map(|g| check_state(&g)).unwrap_or_else(|_| {
            crate::lock::poison("bootstrap::theme_monitor");
            (false, true)
        });
        if shutdown {
            return;
        }
        if skip {
            continue;
        }
        if since_check >= Duration::from_secs(5) {
            since_check = Duration::ZERO;
            push_if_changed(last, weak);
        }
    }
}
