use std::sync::atomic::{AtomicBool, Ordering};

use super::super::{AppState, Msg, UiFlag};

#[test]
fn log_stream_status_stays_out_of_bar() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();
    tx.send(Msg::LogStreamStatus(0, "日志流中断".into()))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.log_status.as_deref(), Some("日志流中断"));
    assert!(res.toast_text.is_none(), "日志流提示不走浮层 toast");
    assert!(res.pull_status.is_none());
    assert!(res.cleanup_result.is_none());

    // 旧 epoch 的提示必须被丢弃，避免落到新容器
    s.log.stream_epoch = 5;
    tx.send(Msg::LogStreamStatus(4, "旧提示".into())).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(res.log_status.is_none());
}

#[test]
fn log_status_is_passed_through_without_dedupe() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    let tx = s.tx.clone();

    tx.send(Msg::LogStreamStatus(0, "正在重连".into())).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.log_status.as_deref(), Some("正在重连"));

    // 提示变化：推送
    tx.send(Msg::LogStreamStatus(0, "已恢复连接".into()))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.log_status.as_deref(), Some("已恢复连接"));

    // 相同文案再次到达也照常透传：清空旧提示的责任在 UI 侧
    // （ui_apply::clear_log_panel / clear_log_status），state 不再镜像 UI 文案。
    tx.send(Msg::LogStreamStatus(0, "已恢复连接".into()))
        .unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(res.log_status.as_deref(), Some("已恢复连接"));
}

#[test]
fn stale_stream_epoch_is_dropped_after_clear() {
    let (state, rx) = AppState::new_test();
    let mut s = state.lock().unwrap();
    s.log.logs.push("old".into());
    s.log.stream_epoch = 5;
    s.clear_logs(); // stream epoch → 6，缓冲清空
    assert!(s.log.logs.is_empty());
    assert_eq!(s.log.stream_epoch, 6);
    assert!(!s.log.history_done);

    let tx = s.tx.clone();
    tx.send(Msg::LogBatch(5, vec!["stale".into()])).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert!(s.log.logs.is_empty(), "旧 epoch 日志必须被丢弃");
    assert!(!res.is_set(UiFlag::LogsChanged));

    tx.send(Msg::LogBatch(6, vec!["fresh".into()])).unwrap();
    let res = s.drain_messages(&rx, None, 10);
    assert_eq!(s.log.logs, vec!["fresh".to_string()]);
    assert!(res.is_set(UiFlag::LogsChanged));
    assert!(s.log.history_done, "收到首条日志后才算历史完成");

    // #4：当前流的结束消息清空 follow_id；旧 epoch 的结束消息不影响新流
    s.log.follow_id = "c1".into();
    tx.send(Msg::LogStreamEnded(6)).unwrap();
    s.drain_messages(&rx, None, 10);
    assert!(s.log.follow_id.is_empty());
    s.log.follow_id = "c2".into();
    tx.send(Msg::LogStreamEnded(5)).unwrap();
    s.drain_messages(&rx, None, 10);
    assert_eq!(s.log.follow_id, "c2");

    // #12：当前流结束同时释放 cancel sender
    //     （stream 在发 Ended 之前已把自己的存活标志置 false）
    s.log.follow_id = "c3".into();
    let (cancel_tx, _cancel_rx) = tokio::sync::watch::channel(());
    s.log.follow_cancel = Some(cancel_tx);
    s.log.follow_active = vec![std::sync::Arc::new(AtomicBool::new(false))];
    tx.send(Msg::LogStreamEnded(6)).unwrap();
    s.drain_messages(&rx, None, 10);
    assert!(s.log.follow_id.is_empty());
    assert!(s.log.follow_cancel.is_none());
    assert!(s.log.follow_active.is_empty());

    // 分组合并日志：一条流结束、另一条仍在跑 → 跟随状态必须保留
    let ep = s.log.stream_epoch;
    s.log.follow_id = "project:demo".into();
    s.log.follow_targets = vec![("a".into(), "[a]".into()), ("b".into(), "[b]".into())];
    s.log.follow_active = vec![
        std::sync::Arc::new(AtomicBool::new(false)),
        std::sync::Arc::new(AtomicBool::new(true)),
    ];
    tx.send(Msg::LogStreamEnded(ep)).unwrap();
    s.drain_messages(&rx, None, 10);
    assert_eq!(s.log.follow_id, "project:demo");
    assert_eq!(s.log.follow_targets.len(), 2);

    // #6：无活动流时 Clear 也必须推进 buffer epoch，失效旧的日志行增量
    s.log.follow_id.clear();
    s.log.logs.push("old".into());
    s.log.history_done = false;
    let before = s.log.log_epoch.load(Ordering::Acquire);
    s.clear_log_buffer();
    assert!(s.log.logs.is_empty());
    assert_eq!(s.log.log_epoch.load(Ordering::Acquire), before + 1);
    // #9：Clear 强制标记历史完成，切回日志 Tab 不会再拉 200 行
    assert!(s.log.history_done);

    // #15：有活动流时 Clear：stream_epoch +1、log_epoch +1、follow_id 保持
    s.log.follow_id = "c4".into();
    s.log.logs.push("x".into());
    let se = s.log.stream_epoch;
    let be = s.log.log_epoch.load(Ordering::Acquire);
    s.clear_log_buffer();
    assert_eq!(s.log.stream_epoch, se + 1);
    assert_eq!(s.log.log_epoch.load(Ordering::Acquire), be + 1);
    assert_eq!(s.log.follow_id, "c4");
    assert!(s.log.logs.is_empty());
    assert!(s.log.history_done);

    // #18：Clear 前的旧 epoch 行必须被丢弃，且不能改变 history_done
    tx.send(Msg::LogBatch(se, vec!["stale-after-clear".into()]))
        .unwrap();
    s.drain_messages(&rx, None, 10);
    assert!(s.log.logs.is_empty());
    assert!(s.log.history_done);

    // #16：空缓冲 + 无活动流时 Clear 不置 history_done，保留后续 tail=200 重试
    s.log.follow_id.clear();
    s.log.logs.clear();
    s.log.history_done = false;
    s.clear_log_buffer();
    assert!(!s.log.history_done);

    // 切容器会重置历史标志
    s.clear_logs();
    assert!(!s.log.history_done);
}
