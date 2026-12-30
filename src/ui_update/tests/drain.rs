use std::collections::HashMap;

use super::super::{AppState, DrainResult, Msg, UiFlag};
use crate::models::ContainerInfo;
use crate::ui_state::SelKind;

#[test]
fn df_rebuilds_drawer_for_selected_stopped_container() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    s.select(SelKind::Container, "c1");
    s.containers = vec![ContainerInfo {
        id: "c1".into(),
        state: "exited".into(),
        ..Default::default()
    }];
    let tx = s.tx.clone();

    tx.send(Msg::ContainerSizes(HashMap::from([("c1".into(), 4096)])))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.is_set(UiFlag::ContainersChanged));
    assert!(
        res.is_set(UiFlag::DrawerChanged),
        "已停止容器没有 stats 推送，df 到达必须重建抽屉磁盘行"
    );
    assert_eq!(s.containers[0].size_rw, 4096);
    assert_eq!(s.containers[0].disk_used, 4096);

    // 卷占用到达同样要刷新抽屉（磁盘 = 可写层 + 挂载卷）
    s.containers[0].volumes = vec!["data".into()];
    tx.send(Msg::VolumeSizes(HashMap::from([("data".into(), 39_000)])))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.is_set(UiFlag::DrawerChanged));
    assert_eq!(s.containers[0].size_rw, 4096);
    assert_eq!(s.containers[0].disk_used, 4096 + 39_000);
}

#[test]
fn df_without_containers_is_not_a_ui_change() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    // 首屏 df 常早于列表到达：数据照写，但不白占一个 UI 应用窗口
    tx.send(Msg::ContainerSizes(HashMap::from([("c1".into(), 1)])))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(!res.has_ui_changes());
    assert_eq!(s.container_sizes.get("c1"), Some(&1));

    // 有容器列表但抽屉不是容器详情（如分组合并日志）时不标记抽屉
    s.select(SelKind::Group, "g1");
    s.containers = vec![ContainerInfo {
        id: "c1".into(),
        ..Default::default()
    }];
    tx.send(Msg::ContainerSizes(HashMap::from([("c1".into(), 2)])))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.is_set(UiFlag::ContainersChanged));
    assert!(!res.is_set(UiFlag::DrawerChanged));
}

#[test]
fn list_refresh_errors_do_not_mark_rows_changed() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    for msg in [
        Msg::Containers(Err("cannot connect".into())),
        Msg::Images(Err("cannot connect".into())),
        Msg::Networks(Err("cannot connect".into())),
        Msg::Volumes(Err("cannot connect".into())),
    ] {
        tx.send(msg).unwrap();
    }
    let res = s.drain_messages(&rx, None, 10);
    assert!(
        !res.is_set(UiFlag::ContainersChanged)
            && !res.is_set(UiFlag::ImagesChanged)
            && !res.is_set(UiFlag::NetworksChanged)
            && !res.is_set(UiFlag::VolumesChanged),
        "列表刷新失败没有新行，不应触发四个列表的无谓重建"
    );
    assert_eq!(res.docker_ok, Some(false), "连通性仍由列表结果表达");
    assert!(res.has_ui_changes(), "红点需要一次 UI 应用");

    tx.send(Msg::Containers(Ok(Vec::new()))).unwrap();
    tx.send(Msg::Networks(Ok(Vec::new()))).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.is_set(UiFlag::ContainersChanged) && res.is_set(UiFlag::NetworksChanged));
}

#[test]
fn network_or_volume_failure_marks_connectivity() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    // 网络/卷失败过去完全静默（红点不亮）；现在与容器/镜像一致
    tx.send(Msg::Networks(Err("cannot connect".into())))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.docker_ok, Some(false));
    assert!(!res.is_set(UiFlag::NetworksChanged), "失败没有新行");

    tx.send(Msg::Volumes(Err("cannot connect".into()))).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.docker_ok, Some(false));
    assert!(!res.is_set(UiFlag::VolumesChanged));
}

#[test]
fn sample_staleness_flags_reach_ui() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    // 只在跃迁时由 bootstrap 发送；这里验证透传与「算一次 UI 变化」
    tx.send(Msg::StatsStale(true)).unwrap();
    tx.send(Msg::DiskStale(true)).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.stats_stale, Some(true));
    assert_eq!(res.disk_stale, Some(true));
    assert!(res.has_ui_changes());
    assert!(
        !res.logs_only(),
        "过期提示必须立刻上屏，不能等日志的宽松窗口"
    );

    tx.send(Msg::StatsStale(false)).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.stats_stale, Some(false));
    assert_eq!(res.disk_stale, None, "没有新跃迁时不重复下发");
}

#[test]
fn stale_processing_is_not_a_ui_change() {
    let mut res = DrainResult::default();
    res.processed = 42;
    assert!(!res.has_ui_changes());
    res.mark(UiFlag::LogsChanged);
    assert!(res.has_ui_changes());
    res = DrainResult::default();
    res.toast_text = Some("x".into());
    assert!(res.has_ui_changes());
}
