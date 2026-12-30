//! docker-panel — 极简 Docker Engine 桌面管理面板
//!
//! Slint 原生 GUI + 软件渲染器，零 GPU 依赖。
//!
//! 线程模型：
//! ┌──────────────┐  ui.run() 阻塞  ┌──────────────────┐
//! │  主线程       │──回调─────────▶│  Mutex<AppState>  │
//! └──────────────┘                 └────────┬─────────┘
//!                                            │ tx.send(Msg)
//! ┌──────────────┐  recv_timeout（锁外阻塞）  ┌▼──────────────────┐
//! │ consumer 线程│◀─────────────────────────│  tokio runtime     │
//! └──────────────┘                          │  events → refresh  │
//!   详见 consumer.rs / event_watch.rs         │  6s stats / 30s df │
//!                                           └───────────────────┘

mod batch;
mod bootstrap;
mod callbacks;
mod callbacks_compose;
mod callbacks_container;
mod callbacks_drawer;
mod callbacks_hosts;
mod callbacks_image;
mod callbacks_netvol;
mod callbacks_settings;
mod callbacks_sftp;
mod callbacks_sort;
mod callbacks_ssh;
mod callbacks_terminal;
mod callbacks_tunnel;
mod callbacks_update;
mod cli;
mod config;
mod consumer;
mod detail_fmt;
mod docker;
mod event_watch;
mod follow_runtime;
mod format;
mod host_switch;
mod hosts;
mod i18n;
mod lock;
mod log_status;
mod models;
mod render;
mod signature;
mod single_instance;
mod slint_gen;
mod ssh;
mod stale;
mod theme;
mod ui_apply;
mod ui_rows;
mod ui_state;
mod ui_update;
mod update;

use std::sync::atomic::Ordering;

use slint::ComponentHandle;

use crate::slint_gen::MainWindow;
use crate::ui_state::AppState;

fn main() {
    // SSH askpass 辅助进程模式：ssh 调起本可执行文件时只走套接字交互，
    // 不初始化 Slint / Docker / 单实例锁。必须在命令行解析之前。
    if let Some(code) = ssh::askpass::helper_main() {
        std::process::exit(code);
    }

    // 命令行参数：--version / -V / --help / --status 在此直接退出，不初始化 Slint、
    // 不连 Docker、不设置 xdg app_id；未知参数按正常启动 GUI 处理。
    match cli::parse_args(std::env::args().skip(1)) {
        cli::CliAction::Version => {
            println!("{}", cli::version_text(env!("CARGO_PKG_VERSION")));
            return;
        }
        cli::CliAction::Help => {
            print!("{}", cli::help_text());
            return;
        }
        // 只读查询：不建锁、不碰窗口，退出码 0=已有实例在跑 / 1=没在跑（脚本可据此判断）
        cli::CliAction::Status => {
            if single_instance::is_running() {
                println!("docker-panel: running");
            } else {
                println!("docker-panel: not running");
                std::process::exit(1);
            }
            return;
        }
        cli::CliAction::Run => {}
    }

    // 启动器布局自愈：旧版用户级安装留下的桌面入口（Exec=~/.local/bin/docker-panel）
    // 在升级到 deb/启动器布局后可能指向已删除的二进制。补一个稳定软链即可恢复；
    // 独立副本布局走不到这里（它本来就有真实文件），普通文件也绝不覆盖。
    update::install::heal_managed_entry();

    // 自愈：如果是从 `.previous` 旧副本跑起来的（自替换重启的已知缺陷），
    // 在正式路径可用时切过去。放在拿单实例锁之前，新进程才能顺利拿到锁。
    if update::install::relaunch_into_canonical() {
        return;
    }

    // 单实例：同一用户只允许一个 GUI 实例。
    // 时机铁律：--version / --help 必须在上面的 cli 分支里就返回，
    // 不能被单实例挡住（看版本号不该要求先关掉正在跑的窗口）。
    // 拿不到锁就不再初始化 Slint / 不连 Docker，提示后以非 0 退出码结束。
    let mut guard = match single_instance::acquire() {
        Ok(single_instance::Acquire::Primary(g)) => Some(g),
        Ok(single_instance::Acquire::AlreadyRunning) => {
            eprintln!(
                "docker-panel: already running, not starting a second window \
                 (single-instance lock held by the existing process; the window raise \
                 is best-effort and a Wayland compositor may ignore it)"
            );
            std::process::exit(1);
        }
        Err(e) => {
            // fail closed：拿不到锁就不启动。抽象锁不依赖任何文件路径，走到这里只可能是
            // 真正的系统错误（fd 耗尽 / 内核限制），此时放行才是多开的入口。
            eprintln!(
                "docker-panel: cannot create the single-instance lock ({e}); \
                 refusing to start a second window"
            );
            std::process::exit(1);
        }
    };

    // 按系统 locale 选择语言（zh_CN / es_ES / fr_FR / de_DE / ru_RU / pt_PT；
    // 其它语言与缺译文回落英文 msgid 源串）
    i18n::init();

    // AppState::new() 返回 (Arc<Mutex<AppState>>, Receiver<Msg>)；
    // Receiver 交给 consumer 线程独占，绝不进 Mutex（防死锁关键）。
    let (state, rx) = AppState::new();

    // 先应用持久化语言偏好（影响 Rust 侧 t() 启动消息），Slint 侧在组件创建后同步。
    let initial_language = match state.lock() {
        Ok(st) => st.language.clone(),
        Err(_) => {
            crate::lock::poison("main::initial_language");
            "auto".to_string()
        }
    };
    i18n::apply(&initial_language);

    // SSH 交互认证 broker：先于主机连接启动，让 askpass helper 有套接字可连。
    match state.lock() {
        Ok(s) => {
            ssh::prompt::init(s.tx.clone());
            ssh::terminal::init(s.tx.clone());
            ssh::sftp::init(s.tx.clone());
            ssh::tunnel::init(s.tx.clone());
            if let Err(e) = ssh::askpass::init() {
                eprintln!("docker-panel: askpass unavailable: {e}");
            }
        }
        Err(_) => crate::lock::poison("askpass::init"),
    }

    // 主机启动：读取 hosts.json，连接活动主机（本地/SSH），并启动后台探测。
    // 首屏列表仍由 spawn_initial_load 发出，但它必须在活动主机客户端就绪之后。
    host_switch::spawn_startup(&state);

    let ui = MainWindow::new().expect("create window");

    // Wayland 下必须显式声明 xdg app_id（= desktop 文件名去掉 .desktop 后缀）：
    // 不设置时窗口没有 app_id，GNOME Shell 无法把它匹配到 docker-panel.desktop，
    // 面板坞（Dock）会显示成「未识别程序」，图标退化成通用占位图。
    // 时机：native window 在 ui.run() 里才创建，此刻设置仍然有效（早于 show）。
    // 仅 Wayland 需要：X11 下 winit 用 argv[0] 回退生成 WM_CLASS（class 段 = docker-panel），
    // 显式设置反而会让 WM_CLASS 的 class 段变空（Slint 固定传 with_name(app_id, "")）。
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        if let Err(e) = slint::set_xdg_app_id("docker-panel") {
            eprintln!("set xdg app id failed: {e:?}");
        }
    }

    // select_bundled_translation 必须在第一个组件创建之后调用
    //（GLOBAL_CONTEXT 随组件创建而初始化，之前调用只会得到 NoTranslationsBundled）；
    // 切换后 translations_dirty 会标脏，@tr 绑定的属性自动重新求值。
    i18n::apply_to_ui(&initial_language);

    // 检测系统主题偏好，灌给 Theme.system_dark —
    // 必须在 bind_callbacks（restore_config 会设置 theme_mode）之前，
    // 否则 theme_mode=auto 时 is_dark 计算不到正确值。
    let initial_dark = theme::detect_system_dark().unwrap_or(false);
    ui.set_system_dark(initial_dark);

    // consumer 线程：Msg 泵 → UI 更新
    let consumer_handle = consumer::spawn(state.clone(), rx, ui.as_weak());
    // 事件驱动 / 6s stats / 30s df 由 host_switch 在活动主机连接成功后启动；
    // 切换主机时会递增代际，旧的循环自动退出。
    // 自动更新：启动 10s 后检查一次，之后每 30min 唤醒判断（1h 节流）
    update::spawn_scheduler(&state);

    // 系统主题热切换监听（auto 模式下每 5s poll gsettings，值翻转才推给 UI）
    let theme_monitor = bootstrap::spawn_theme_monitor(&ui, &state);

    callbacks::bind_callbacks(&ui, &state);

    // 第二条实例通过锁文件旁的 socket 发来 raise 请求时，尽力把窗口带回前台。
    // 这里只做 show + 取消最小化 + 重绘：是否真的置顶由 compositor / WM 决定。
    // Wayland 下客户端没有激活自己的权限（协议层限制见 single_instance.rs 文件头），
    // 通常只会变成一次重绘；X11 下能否夺焦同样取决于 WM 的焦点策略。
    if let Some(g) = guard.as_mut() {
        let weak = ui.as_weak();
        g.spawn_raise_listener(move || {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.show();
                    ui.window().set_minimized(false);
                    ui.window().request_redraw();
                }
            });
        });
    }

    let _ = ui.run();

    // 更新后的重启：先释放单实例锁、再拉起新进程（顺序不能反过来）。
    // 反过来就是 0.7.12–0.7.14 的缺陷：新进程在旧进程仍持锁时启动 → 连上旧 listener
    // → 判为 AlreadyRunning 后退出；旧进程随后也退出 → 应用直接消失。
    let restarting = crate::lock::acquire(&state, "main::restart")
        .map(|s| s.update.restart_on_exit)
        .unwrap_or(false);

    // 优雅退出：shutdown flag → consumer / theme-monitor 轮询发现后 break → join
    if let Some(s) = crate::lock::acquire(&state, "main::shutdown") {
        s.shutdown.store(true, Ordering::Relaxed);
        s.persist(); // 退出落盘（搜索词等高频变更项只在此处保存）
    }

    if restarting {
        // 同步释放锁：InstanceGuard::drop 会 unlink socket（listener 已移交 raise
        // 线程时只剩 unlink），新进程随后才能 bind。再交给独立短命 launcher 延时
        // exec 新二进制：拉起动作不依赖后台线程退出的快慢。
        single_instance::release_then(guard.take(), || {
            if let Err(e) = update::install::restart_detached() {
                eprintln!("docker-panel: relaunch after update failed: {e}");
            }
        });
    }

    let _ = consumer_handle.join();
    let _ = theme_monitor.join();
}
