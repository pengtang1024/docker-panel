use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

/// 每个用例独占一个临时目录，避免并行测试互相干扰。
fn temp_path(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!("dp-si-{}-{n}-{tag}", std::process::id()))
        .join("docker-panel.sock")
}

/// 每个用例独占一个临时目录（不预先建目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("dp-si-{}-{n}-{tag}", std::process::id()))
}

fn cleanup(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn primary(path: &Path) -> InstanceGuard {
    match acquire_in(path).expect("acquire") {
        Acquire::Primary(g) => g,
        Acquire::AlreadyRunning => panic!("首个实例应拿到锁"),
    }
}

#[test]
fn acquire_primary_succeeds() {
    let path = temp_path("primary");
    let _guard = primary(&path);
    assert!(path.exists(), "socket 文件应已创建");
    cleanup(&path);
}

#[test]
fn second_acquire_reports_already_running() {
    let path = temp_path("second");
    let first = primary(&path);
    let second = acquire_in(&path).expect("second");
    assert!(
        matches!(second, Acquire::AlreadyRunning),
        "第二个实例必须被判定为已运行"
    );
    drop(first);
    cleanup(&path);
}

#[test]
fn raise_request_reaches_listener() {
    let path = temp_path("raise");
    let mut first = primary(&path);
    let (tx, rx) = std::sync::mpsc::channel();
    first.spawn_raise_listener(move || {
        let _ = tx.send(());
    });

    let second = acquire_in(&path).expect("second");
    assert!(
        matches!(second, Acquire::AlreadyRunning),
        "第二个实例必须被判定为已运行"
    );
    // 前置请求是否生效由 compositor 决定，但「请求确实送达主实例」必须成立
    rx.recv_timeout(std::time::Duration::from_secs(2))
        .expect("主实例的 raise 监听线程应收到请求");

    drop(second);
    drop(first);
    cleanup(&path);
}

#[test]
fn release_allows_reacquire() {
    let path = temp_path("release");
    let first = primary(&path);
    drop(first);
    assert!(!path.exists(), "Drop 后应删除 socket 文件");
    let again = acquire_in(&path).expect("again");
    assert!(matches!(again, Acquire::Primary(_)), "释放后可再次获取");
    cleanup(&path);
}

#[test]
fn launch_after_release_gets_lock() {
    let path = temp_path("launch");
    let guard = primary(&path);
    // 模拟「旧进程释放锁 → launcher 拉起新进程」：闭包里的 acquire 必须成功
    let acquired = release_then(Some(guard), || acquire_in(&path).expect("reacquire"));
    assert!(
        matches!(acquired, Acquire::Primary(_)),
        "锁释放后新进程必须能接管"
    );
    cleanup(&path);
}

#[test]
fn release_with_raise_listener_allows_reacquire() {
    let path = temp_path("raise-release");
    let mut guard = primary(&path);
    // 生产路径：文件 socket 已移交 raise 线程，Drop 只剩 remove_file；
    // 抽象锁仍在 guard 里，必须在 Drop 时释放，否则新实例抢不到锁。
    guard.spawn_raise_listener(|| {});
    let acquired = release_then(Some(guard), || acquire_in(&path).expect("reacquire"));
    assert!(
        matches!(acquired, Acquire::Primary(_)),
        "监听线程仍持有旧 listener 时，unlink 后新实例也必须能接管"
    );
    cleanup(&path);
}

#[test]
fn launch_while_lock_held_fails_fast() {
    let path = temp_path("held");
    let holder = primary(&path);
    // 锁一直没释放：只尝试一次，拿到 AlreadyRunning 就结束（没有重试循环）
    let mut attempts = 0;
    let acquired = release_then(None, || {
        attempts += 1;
        acquire_in(&path).expect("attempt")
    });
    assert!(matches!(acquired, Acquire::AlreadyRunning));
    assert_eq!(attempts, 1, "锁未释放时只尝试一次，不堆积进程");
    drop(holder);
    cleanup(&path);
}

#[test]
fn deleted_socket_file_still_blocks_second_instance() {
    // 2026-11-16 事故的复现：外部把锁文件删掉后，旧实现里任何新进程都能 bind 成功
    let path = temp_path("deleted");
    let first = primary(&path);
    std::fs::remove_file(&path).expect("删掉锁文件");
    assert!(!path.exists());

    let second = acquire_in(&path).expect("second");
    assert!(
        matches!(second, Acquire::AlreadyRunning),
        "锁文件被删掉后仍必须判为已运行（抽象锁不落盘）"
    );
    drop(second);
    drop(first);
    cleanup(&path);
}

#[test]
fn deleted_socket_file_still_visible_to_status() {
    let path = temp_path("deleted-status");
    let first = primary(&path);
    std::fs::remove_file(&path).expect("删掉锁文件");
    assert!(is_running_in(&path), "--status 也要能看见删掉文件的实例");
    drop(first);
    assert!(!is_running_in(&path), "实例退出后 --status 必须转 false");
    cleanup(&path);
}

#[test]
fn status_reports_live_instance() {
    let path = temp_path("status");
    assert!(!is_running_in(&path), "空目录里不该有实例");
    let guard = primary(&path);
    assert!(is_running_in(&path), "拿锁后 --status 必须为真");
    drop(guard);
    assert!(!is_running_in(&path), "释放后 --status 必须为假");
    cleanup(&path);
}

#[test]
fn stale_socket_does_not_block() {
    let path = temp_path("stale");
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    // 模拟崩溃残留：绑上监听后直接丢弃（不删文件、不关路径）
    drop(UnixListener::bind(&path).expect("bind stale"));
    assert!(path.exists(), "残留 socket 文件应在");

    let acquired = acquire_in(&path).expect("acquire over stale");
    match acquired {
        Acquire::Primary(_) => {}
        Acquire::AlreadyRunning => panic!("陈旧锁不应阻塞启动"),
    }
    cleanup(&path);
}

#[test]
fn stale_regular_file_does_not_block() {
    let path = temp_path("file");
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    std::fs::write(&path, b"not a socket").expect("write");
    let acquired = acquire_in(&path).expect("acquire over file");
    assert!(matches!(acquired, Acquire::Primary(_)));
    cleanup(&path);
}

#[test]
fn stale_primary_socket_is_reclaimed_on_acquire() {
    // kill -9 / 断电：Drop 没跑，socket 文件留下但没有监听者。
    // 拿到抽象锁后必须在主路径上回收重绑，而不是悄悄退到回落路径。
    let dir = temp_dir("reclaim");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let primary = dir.join("docker-panel.sock");
    let fallback = dir.join("fallback.sock");
    drop(UnixListener::bind(&primary).expect("bind stale"));

    let (path, listener) = attach_file_socket(&[primary.clone(), fallback.clone()]);
    assert_eq!(path.as_deref(), Some(primary.as_path()), "应回收主路径");
    let listener = listener.expect("主路径必须重新绑定成功");
    assert!(request_raise(&primary), "回收后主路径必须能收到 raise");
    assert!(!fallback.exists(), "没被用到的回落路径不应留下文件");

    drop(listener);
    cleanup(&primary);
}

#[test]
fn stale_fallback_socket_is_cleaned_when_primary_binds() {
    let dir = temp_dir("fallback-clean");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let primary = dir.join("docker-panel.sock");
    let fallback = dir.join("fallback.sock");
    drop(UnixListener::bind(&fallback).expect("bind stale fallback"));

    let (path, listener) = attach_file_socket(&[primary.clone(), fallback.clone()]);
    assert_eq!(path.as_deref(), Some(primary.as_path()));
    assert!(!fallback.exists(), "主路径可用时必须清掉回落的陈旧 socket");

    drop(listener);
    cleanup(&primary);
}

#[test]
fn live_file_socket_is_never_deleted() {
    // 同名的活监听者（另一个 netns / 旧版本）连得上，绝不能当成残留删掉。
    let dir = temp_dir("live-foreign");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let primary = dir.join("docker-panel.sock");
    let fallback = dir.join("fallback.sock");
    let live = UnixListener::bind(&primary).expect("bind live");

    let (path, listener) = attach_file_socket(&[primary.clone(), fallback.clone()]);
    assert_eq!(path.as_deref(), Some(fallback.as_path()), "应改用回落路径");
    assert!(primary.exists(), "活着的 socket 文件不许删");
    assert!(request_raise(&primary), "活着的那一份必须仍可连接");

    drop(listener);
    drop(live);
    cleanup(&primary);
}

#[test]
fn global_lock_name_depends_only_on_uid() {
    let name = uid_lock_name();
    if let Some(uid) = current_uid() {
        assert_eq!(name, format!("docker-panel-lock-{uid}"));
    }
    // 路径变化不改变全局锁名（这正是 TMPDIR 不同也能互斥的原因）
    let a = exclusive_names(Path::new("/run/user/1000/docker-panel-1000.sock"));
    let b = exclusive_names(Path::new("/tmp/docker-panel-1000.sock"));
    assert_eq!(a[0], b[0], "全局锁名必须与路径无关");
    assert_eq!(a[0], name);
    // 两个名字都必须参与绑定：全局名 + 路径派生名（后者兼容旧版本）
    assert_eq!(a.len(), 2);
    assert_ne!(a[0], a[1]);
}

#[test]
fn occupied_global_lock_name_blocks_acquisition() {
    // 用测试专属名字，避免碰到生产锁（机器上可能正跑着 GUI）
    let name = format!("dp-test-{}-global", std::process::id());
    let _held = bind_abstract(&name).expect("首个抽象锁应能绑上");
    let names = vec![name, "dp-test-second".to_string()];
    match bind_exclusives(&names, None) {
        Ok(None) => {}
        Ok(Some(_)) => panic!("同名抽象锁已被占用，不应再绑上"),
        Err(e) => panic!("绑定出错：{e}"),
    }
}

#[test]
fn default_path_is_uid_derived_and_ignores_xdg_runtime_dir() {
    let expected = match current_uid() {
        Some(uid) => format!("docker-panel-{uid}.sock"),
        None => format!("docker-panel-{}.sock", sanitized_user()),
    };
    // 关键回归：旧实现跟随 XDG_RUNTIME_DIR，桌面与终端两套路径 → 互不冲突 → 多开。
    // 这里伪造一个不同的 XDG_RUNTIME_DIR，锁文件名与所在父目录都不许跟着变。
    std::env::set_var("XDG_RUNTIME_DIR", "/nonexistent/dp-fake-xdg");
    let path = default_path();
    assert_eq!(
        path.file_name().and_then(|s| s.to_str()),
        Some(expected.as_str())
    );
    assert!(!path.to_string_lossy().contains("dp-fake-xdg"));
}
