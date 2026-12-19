//! 跨平台的输入法宿主同步状态机。
//!
//! Android 端键盘弹起时，真正持有文本的是 Java 侧那个 1×1 的隐藏 EditText
//! （下称「代理」）：输入法把整段文本快照回传给 Rust，Rust 只负责绘制与
//! 业务逻辑。只要 Rust 程序化改动了输入框缓冲区（提交后清空、校验截断、
//! 登录失败清密码……）而没有同步代理，下一次按键时输入法会把「旧文本 + 新
//! 字符」整串送回来，被删掉的内容就复现了。
//!
//! 这里把同步规则抽成纯逻辑，便于在桌面端做单元测试：
//! * 每次程序化替换代理文本都领一个递增的代次（generation）；
//! * Java 侧在 UI 线程真正执行完 `setText()` 后才回执该代次；
//! * 回执到达前收到的一切文本快照都可能基于旧文本生成，必须丢弃；
//! * 如果 Java 侧一直不回执（页面已销毁等），超时后自动放行，避免输入
//!   被永久吞掉；
//! * `host_text` 记录代理当前内容，聚焦的输入框发现自己的缓冲区与代理
//!   不一致时，可据此把当前值重新推回代理。

#[derive(Debug, Default)]
pub(crate) struct HostSyncGate {
    /// 最近一次请求替换代理文本时领取的代次。
    next_gen: u64,
    /// Java 侧已确认完成替换的最大代次。
    acked_gen: u64,
    /// 最近一次请求替换的（单调）毫秒时间戳。
    requested_at_ms: u64,
    /// 代理（隐藏 EditText）当前持有的文本。
    host_text: String,
}

impl HostSyncGate {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 代理当前持有的文本。
    pub(crate) fn host_text(&self) -> &str {
        &self.host_text
    }

    /// 输入框缓冲区是否已经和代理不一致（需要把缓冲区推回代理）。
    pub(crate) fn differs(&self, field_text: &str) -> bool {
        self.host_text != field_text
    }

    /// 输入法回传的快照被采纳后，代理的内容就是这段文本。
    pub(crate) fn note_snapshot(&mut self, text: &str) {
        self.host_text = text.to_owned();
    }

    /// Rust 即将把代理文本替换成 `text`，返回用于回执匹配的代次。
    pub(crate) fn request_replace(&mut self, text: &str, now_ms: u64) -> u64 {
        self.next_gen += 1;
        self.host_text = text.to_owned();
        self.requested_at_ms = now_ms;
        self.next_gen
    }

    /// Java 侧在 UI 线程完成 `setText()` 后的回执。
    pub(crate) fn ack(&mut self, gen: u64) {
        if gen > self.acked_gen {
            self.acked_gen = gen;
        }
    }

    /// 是否还有替换请求未得到 Java 侧回执。
    pub(crate) fn pending(&self) -> bool {
        self.acked_gen < self.next_gen
    }

    /// 当前是否应丢弃输入法快照（替换尚未落到 UI 线程，快照可能是旧文本）。
    /// 超过 `timeout_ms` 仍未回执时自动放行并视为已确认。
    pub(crate) fn snapshots_blocked(&mut self, now_ms: u64, timeout_ms: u64) -> bool {
        if !self.pending() {
            return false;
        }
        if now_ms.saturating_sub(self.requested_at_ms) < timeout_ms {
            return true;
        }
        // 一直没等到回执（Activity 已销毁 / JNI 调用失败）：放行，不能让
        // 用户永远打不进字。
        self.acked_gen = self.next_gen;
        false
    }
}
