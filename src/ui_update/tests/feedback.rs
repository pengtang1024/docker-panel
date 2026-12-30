use super::super::{AppState, Msg, UiFlag};

#[test]
fn operation_refresh_relies_on_events_except_cleanup() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    // 容器/镜像/网络/卷操作都会发 /events（事件侧统一刷一轮），不再自己刷
    tx.send(Msg::ActionDone("ok".into(), Ok("ok".into())))
        .unwrap();
    tx.send(Msg::PullDone(Ok("pulled".into()))).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(
        !res.is_set(UiFlag::RefreshNow),
        "操作与拉取交给 /events，不额外全量刷新"
    );

    // prune 的事件支持按版本而异 → 保留立即刷新兜底
    tx.send(Msg::CleanupDone(Ok("cleaned".into()))).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(
        res.is_set(UiFlag::RefreshNow),
        "清理必须立即刷新，不能依赖 prune 事件"
    );
}

#[test]
fn feedback_goes_to_its_own_channel_never_the_bottom_bar() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    // 1) 操作成功：不产生任何提示（行状态由 /events 刷新后可见）
    tx.send(Msg::ActionDone("Container stopped".into(), Ok("ok".into())))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.toast_text.is_none(), "成功操作不该弹提示");
    assert!(!res.is_set(UiFlag::Toast));
    assert!(res.pull_status.is_none() && res.cleanup_result.is_none());

    // 2) 操作失败：浮层 toast（2.5s 自动消失），底栏不接收
    tx.send(Msg::ActionDone(
        "Failed to stop".into(),
        Err("cannot connect".into()),
    ))
    .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.toast_text.is_some(), "失败必须有可见反馈");
    assert!(res.is_set(UiFlag::Toast));

    // 3) 拉取进度 / 失败：只写拉取弹窗的状态行，弹窗保持打开
    tx.send(Msg::PullProgress("Downloading 42%".into()))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.pull_status.as_deref(), Some("Downloading 42%"));
    assert!(res.toast_text.is_none(), "拉取进度不该占用浮层");

    tx.send(Msg::PullDone(Err("no such image".into()))).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.pull_status.is_some());
    assert!(res.is_set(UiFlag::ResetPullBusy));
    assert!(!res.is_set(UiFlag::ClosePull), "失败必须让弹窗留着看原因");

    // 4) 清理结果：回到清理弹窗的结果视图，不弹 toast
    tx.send(Msg::CleanupDone(Ok("Stopped containers: 2 removed".into())))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(
        res.cleanup_result.as_deref(),
        Some("Stopped containers: 2 removed")
    );
    assert!(res.toast_text.is_none(), "清理结果待在自己的弹窗里");
    assert!(
        !res.is_set(UiFlag::Toast),
        "清理结果不触发浮层（否则同一件事提示两遍）"
    );
}

#[test]
fn action_result_does_not_claim_docker_connectivity() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    tx.send(Msg::ActionDone("Container stopped".into(), Ok("ok".into())))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(
        res.docker_ok.is_none(),
        "操作成功不代表连通性，连通性只由列表刷新结果决定"
    );

    // 操作失败 + 列表刷新失败：红点必须能显示（不再被操作消息置真掩盖）
    tx.send(Msg::ActionDone(
        "Failed to stop".into(),
        Err("cannot connect".into()),
    ))
    .unwrap();
    tx.send(Msg::Images(Err("cannot connect".into()))).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.docker_ok, Some(false));
}
