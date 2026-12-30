use std::time::Duration;

use bollard::models::{EventMessage, EventMessageTypeEnum};

use crate::ui_state::refresh::Kinds;

/// 断流重连退避上限。
const RETRY_MAX: Duration = Duration::from_secs(30);

/// 一次事件流的结局。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum WatchEnd {
    /// 连接建立后断流 / 被 Docker 关闭（走重连）
    Ended,
    /// 连不上（Docker 不可达），保持退避
    Failed,
    /// 应用正在退出
    Shutdown,
    /// 主机已切换，旧事件流应退出
    Stale,
}

/// 连接状态机：把「连接建立」的判定集中在一处，保证每次跃迁只补一次刷新。
///
/// `connected` 由 `watch` 在流结束后置 false；`on_connected` 返回 true 表示
/// 这是「从不可用变为可用」的那一次（含首次成功），调用方据此补一次全量刷新。
#[derive(Default)]
pub(super) struct ConnState {
    connected: bool,
}

impl ConnState {
    pub(super) fn on_connected(&mut self) -> bool {
        let was_down = !self.connected;
        self.connected = true;
        was_down
    }

    pub(super) fn on_disconnected(&mut self) {
        self.connected = false;
    }
}

/// 事件类型 → 需要刷新的资源（只刷变化的那一路：容器启停不必重拉镜像 / 网络 / 卷）。
///
/// 镜像的「被引用容器数」不在这里补：容器列表到达后由应用侧本地重算，
/// 比再发一次 `/images/json`（≈50ms）便宜得多。
pub(super) fn kinds_of(ev: &EventMessage) -> Kinds {
    match ev.typ {
        Some(EventMessageTypeEnum::CONTAINER) => Kinds::CONTAINERS,
        Some(EventMessageTypeEnum::IMAGE) => Kinds::IMAGES,
        Some(EventMessageTypeEnum::NETWORK) => Kinds::NETWORKS,
        Some(EventMessageTypeEnum::VOLUME) => Kinds::VOLUMES,
        // 过滤条件已限定四种类型，走到这里说明 Docker 给了新类型：宁可全量
        _ => Kinds::ALL,
    }
}

/// 高频且不改变列表可见状态的事件：健康检查（每次探针都发）与 exec / attach 生命周期。
/// 其余动作一律当成「可能需要重刷」，宁可多刷一次也不漏刷。
pub(super) fn is_noise(ev: &EventMessage) -> bool {
    let known_type = ev.typ.as_ref().is_some_and(|t| {
        matches!(
            t,
            EventMessageTypeEnum::CONTAINER
                | EventMessageTypeEnum::IMAGE
                | EventMessageTypeEnum::NETWORK
                | EventMessageTypeEnum::VOLUME
        )
    });
    if !known_type {
        return true;
    }
    let action = ev.action.as_deref().unwrap_or_default();
    action.is_empty()
        || action.starts_with("health_status")
        || action.starts_with("exec_")
        || action == "attach"
        || action == "detach"
}

/// 1s, 2s, 4s, 8s, 16s, 30s（封顶）
pub(super) fn backoff(attempt: u32) -> Duration {
    Duration::from_secs(1u64 << attempt.min(5)).min(RETRY_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(typ: EventMessageTypeEnum, action: &str) -> EventMessage {
        EventMessage {
            typ: Some(typ),
            action: Some(action.into()),
            ..Default::default()
        }
    }

    #[test]
    fn known_actions_refresh() {
        assert!(!is_noise(&ev(EventMessageTypeEnum::CONTAINER, "start")));
        assert!(!is_noise(&ev(EventMessageTypeEnum::CONTAINER, "destroy")));
        assert!(!is_noise(&ev(EventMessageTypeEnum::IMAGE, "tag")));
        assert!(!is_noise(&ev(EventMessageTypeEnum::VOLUME, "create")));
    }

    #[test]
    fn unknown_actions_still_refresh() {
        // 黑名单的意义：Docker 新增或我们没列到的动作不能静默漏掉
        assert!(!is_noise(&ev(EventMessageTypeEnum::CONTAINER, "commit")));
        assert!(!is_noise(&ev(EventMessageTypeEnum::CONTAINER, "prune")));
    }

    #[test]
    fn ignores_noise() {
        // health_status 每次健康检查都会发，不能按它的节奏重刷整个台账
        assert!(is_noise(&ev(
            EventMessageTypeEnum::CONTAINER,
            "health_status: healthy"
        )));
        assert!(is_noise(&ev(EventMessageTypeEnum::CONTAINER, "exec_start")));
        assert!(is_noise(&ev(EventMessageTypeEnum::CONTAINER, "attach")));
        assert!(is_noise(&ev(EventMessageTypeEnum::DAEMON, "start")));
        assert!(is_noise(&ev(EventMessageTypeEnum::CONTAINER, "")));
    }

    #[test]
    fn backoff_is_capped() {
        assert_eq!(backoff(1), Duration::from_secs(2));
        assert_eq!(backoff(5), RETRY_MAX);
        assert_eq!(backoff(99), RETRY_MAX);
    }

    /// 每次 `on_connected` 是否要补刷新（1 = 要，0 = 已在连接中）
    fn refresh_count(conn: &mut ConnState) -> usize {
        conn.on_connected() as usize
    }

    #[test]
    fn first_connect_success_refreshes_exactly_once() {
        let mut conn = ConnState::default();
        assert_eq!(refresh_count(&mut conn), 1, "首次连接成功必须补一次刷新");
        // 同一条连接内重复判定不再补
        assert_eq!(refresh_count(&mut conn), 0);
    }

    #[test]
    fn reconnect_after_stream_end_refreshes_exactly_once() {
        let mut conn = ConnState::default();
        let mut total = refresh_count(&mut conn); // 首连成功
        conn.on_disconnected(); // 断流
        total += refresh_count(&mut conn);
        conn.on_disconnected();
        total += refresh_count(&mut conn);
        assert_eq!(total, 3, "两次断流重连各补一次，且每次跃迁只触发一次");
    }

    #[test]
    fn consecutive_failures_then_success_refreshes_exactly_once() {
        let mut conn = ConnState::default();
        // 连续失败：连不上，不补刷新
        for _ in 0..3 {
            conn.on_disconnected();
        }
        assert_eq!(refresh_count(&mut conn), 1, "连续失败后的首次成功只补一次");
        // 失败不会累积成多次刷新
        conn.on_disconnected();
        conn.on_disconnected();
        assert_eq!(refresh_count(&mut conn), 1);
    }
}
