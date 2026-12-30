use std::time::{Duration, Instant};

use crate::ui_state::refresh::Kinds;

/// 事件合并窗口：400ms 内连续到达的事件只触发一次刷新。
const DEBOUNCE: Duration = Duration::from_millis(400);

/// 事件合并窗口的状态机：窗口内首事件立即刷新（leading edge，动作反馈要快），
/// 窗口内后续事件**记账**而不是丢弃 —— 窗口到期由事件循环补刷一次（trailing edge）。
///
/// 曾经只丢不补：`start` 之后 400ms 内到达的 `stop` 会被吞掉，列表和真实状态
/// 一直不一致到下一个事件为止（同一窗口里只有「最后一次变化」是真相）。
#[derive(Default)]
pub(super) struct Debouncer {
    /// 上一次触发刷新（或窗口到期）的时刻。
    last: Option<Instant>,
    /// 窗口内是否有被压住的事件（有 → 到期要补刷）。
    pending: bool,
    /// 窗口内被压住的事件需要刷新的资源种类（到期补刷用）。
    kinds: Kinds,
}

impl Debouncer {
    /// 收到一个非噪声事件：Some(kinds) = 立刻刷新这批资源，None = 已被窗口吸收、等到期。
    pub(super) fn on_event(&mut self, now: Instant, kinds: Kinds) -> Option<Kinds> {
        match self.last {
            Some(t) if now.duration_since(t) < DEBOUNCE => {
                self.pending = true;
                self.kinds.insert(kinds);
                None
            }
            _ => {
                self.last = Some(now);
                self.pending = false;
                Some(kinds)
            }
        }
    }

    /// 有待补刷时返回窗口到期的时刻（事件循环据此 `select!` 一个定时器）。
    pub(super) fn deadline(&self) -> Option<Instant> {
        if self.pending {
            self.last.map(|t| t + DEBOUNCE)
        } else {
            None
        }
    }

    /// 窗口到期、补刷完成：返回窗口内累计的资源种类，并从这一刻重新开窗。
    pub(super) fn on_flushed(&mut self, now: Instant) -> Kinds {
        self.last = Some(now);
        self.pending = false;
        std::mem::replace(&mut self.kinds, Kinds::NONE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 窗口内首事件立即刷新：动作反馈要快（领先沿）。
    #[test]
    fn first_event_refreshes_immediately() {
        let mut d = Debouncer::default();
        let t0 = Instant::now();
        assert_eq!(d.on_event(t0, Kinds::CONTAINERS), Some(Kinds::CONTAINERS));
        assert_eq!(d.deadline(), None, "没有待补刷事件时不应排定时器");
    }

    /// 窗口内后续事件必须记账并排出到期定时器 —— 这是曾经丢了刷新的场景：
    /// `start` 后 400ms 内的 `stop` 若被吞掉，列表会一直停在 running。
    #[test]
    fn suppressed_event_schedules_trailing_flush() {
        let mut d = Debouncer::default();
        let t0 = Instant::now();
        assert_eq!(d.on_event(t0, Kinds::CONTAINERS), Some(Kinds::CONTAINERS));
        assert_eq!(
            d.on_event(t0 + Duration::from_millis(100), Kinds::CONTAINERS),
            None,
            "窗口内应被吸收"
        );
        assert_eq!(d.deadline(), Some(t0 + DEBOUNCE), "必须排到期补刷");
        // 窗口内混入另一种资源：到期时要一起刷（种类必须累加，不能只留最后一条）
        assert_eq!(
            d.on_event(t0 + Duration::from_millis(300), Kinds::IMAGES),
            None
        );
        assert_eq!(d.deadline(), Some(t0 + DEBOUNCE), "多处事件共用同一窗口");

        let flushed = d.on_flushed(t0 + DEBOUNCE);
        assert!(flushed.contains(Kinds::CONTAINERS) && flushed.contains(Kinds::IMAGES));
        assert!(d.on_flushed(t0 + DEBOUNCE).is_empty(), "取走后再取应为空");
        assert_eq!(d.deadline(), None, "补刷后窗口重置");
        assert_eq!(
            d.on_event(t0 + DEBOUNCE + DEBOUNCE, Kinds::VOLUMES),
            Some(Kinds::VOLUMES),
            "补刷后从该刻重新开窗，窗口外的下一个事件立即刷新"
        );
    }

    /// 窗口外的第一个事件立即刷新，不需要等定时器。
    #[test]
    fn event_after_window_refreshes_immediately() {
        let mut d = Debouncer::default();
        let t0 = Instant::now();
        assert_eq!(d.on_event(t0, Kinds::CONTAINERS), Some(Kinds::CONTAINERS));
        assert_eq!(
            d.on_event(t0 + DEBOUNCE, Kinds::CONTAINERS),
            Some(Kinds::CONTAINERS)
        );
        assert_eq!(d.deadline(), None);
    }
}
