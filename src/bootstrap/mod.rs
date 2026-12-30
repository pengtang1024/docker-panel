//! 后台任务启动：stats 采样 interval + 首屏数据加载 + 系统主题热切换监听

use std::sync::atomic::Ordering;

use crate::docker::{container_sizes, volume_sizes, with_timeout};
use crate::models::Msg;
use crate::stale::{StaleTracker, DISK_STALE_ROUNDS, STATS_STALE_ROUNDS};
use crate::ui_state::{SharedState, DISK_USAGE_INTERVAL};

mod initial_load;
mod theme_monitor;

pub use initial_load::spawn_initial_load;
pub use theme_monitor::spawn_theme_monitor;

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
