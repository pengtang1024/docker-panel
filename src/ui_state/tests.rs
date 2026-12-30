use super::*;

#[test]
fn container_sizes_come_from_df_cache() {
    let (state, _rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    s.containers = vec![
        crate::models::ContainerInfo {
            id: "a".to_string(),
            ..Default::default()
        },
        crate::models::ContainerInfo {
            id: "b".to_string(),
            ..Default::default()
        },
    ];
    s.container_sizes.insert("a".to_string(), 4096);
    s.volume_sizes.insert("data".to_string(), 39_000);
    s.containers[0].volumes = vec!["data".to_string()];
    s.apply_container_sizes();
    // size_rw 保持可写层本义；disk_used = 镜像（测试无镜像 → 0）+ 可写层 + 挂载卷
    assert_eq!(s.containers[0].size_rw, 4096);
    assert_eq!(s.containers[0].disk_used, 4096 + 39_000);
    // 没采到的容器归零，不残留上一轮数字
    assert_eq!(s.containers[1].size_rw, 0);
    assert_eq!(s.containers[1].disk_used, 0);
}

#[test]
fn follow_alive_flag_controls_idempotence() {
    let (state, _rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    assert!(!s.follow_is_alive());
    s.log.follow_active = vec![Arc::new(AtomicBool::new(true))];
    assert!(s.follow_is_alive());
    // 多路合并流：只要还有一条在跑就仍然存活
    s.log.follow_active = vec![
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(true)),
    ];
    assert!(s.follow_is_alive());
    s.log.follow_active = vec![Arc::new(AtomicBool::new(false))];
    assert!(!s.follow_is_alive());
    s.log.follow_active.clear();
    assert!(!s.follow_is_alive());
}
