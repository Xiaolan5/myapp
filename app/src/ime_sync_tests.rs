// 测试模块（自 lib.rs 拆出）：ime_sync_tests
// 覆盖「程序化清空后旧文本复现」相关的宿主同步规则。

use super::*;
use crate::ime_sync::HostSyncGate;

/// 请求替换代理文本后、Java 回执前到达的快照必须全部丢弃；回执后新快照
/// 正常生效。
#[test]
fn stale_snapshots_are_blocked_until_java_acks() {
    let mut gate = HostSyncGate::new();
    gate.note_snapshot("1234");
    let gen = gate.request_replace("", 100);
    assert!(gate.pending());
    assert_eq!(gate.host_text(), "");
    assert!(gate.snapshots_blocked(110, 600));
    // 旧文本在途快照不能被采纳：host_text 仍保持程序化写入的值。
    assert!(!gate.differs(""));
    gate.ack(gen);
    assert!(!gate.pending());
    assert!(!gate.snapshots_blocked(111, 600));
    gate.note_snapshot("5");
    assert_eq!(gate.host_text(), "5");
    assert!(!gate.differs("5"));
}

/// 连续两次替换时，第一次的回执不能提前放行第二次替换。
#[test]
fn older_ack_does_not_release_newer_sync() {
    let mut gate = HostSyncGate::new();
    let first = gate.request_replace("a", 0);
    let second = gate.request_replace("ab", 10);
    gate.ack(first);
    assert!(gate.pending());
    assert!(gate.snapshots_blocked(20, 600));
    gate.ack(second);
    assert!(!gate.pending());
    assert!(!gate.snapshots_blocked(21, 600));
}

/// Java 侧始终不回执（页面销毁 / JNI 失败）时，超时后必须放行输入。
#[test]
fn gate_releases_after_timeout() {
    let mut gate = HostSyncGate::new();
    let _gen = gate.request_replace("", 1_000);
    assert!(gate.snapshots_blocked(1_100, 600));
    assert!(!gate.snapshots_blocked(1_601, 600));
    assert!(!gate.pending());
}

/// 聚焦输入框发现缓冲区与代理不一致时，应重新把当前缓冲区推回代理。
#[test]
fn focused_field_pushes_buffer_when_proxy_drifts() {
    let mut gate = HostSyncGate::new();
    gate.note_snapshot("wrong-pass");
    // 例如登录失败清空密码但没有显式调用同步：下一帧输入框自己发现漂移。
    assert!(gate.differs(""));
    let gen = gate.request_replace("", 500);
    assert_eq!(gate.host_text(), "");
    assert!(!gate.differs(""));
    gate.ack(gen);
    assert!(!gate.pending());
}

/// 复现用户反馈的完整路径：删除后重新输入，被删内容不能复活。
#[test]
fn deleted_text_cannot_resurrect_after_programmatic_clear() {
    let mut gate = HostSyncGate::new();
    // 代理里是 "1234"，用户删到 "123"。
    gate.note_snapshot("1234");
    gate.note_snapshot("123");
    assert_eq!(gate.host_text(), "123");
    // 业务逻辑清空输入框并请求替换代理。
    let gen = gate.request_replace("", 2_000);
    // UI 线程还没执行 setText("") 时，一条基于旧文本的 "123" 快照到了。
    assert!(gate.snapshots_blocked(2_005, 600));
    // UI 线程执行完并回执。
    gate.ack(gen);
    assert!(!gate.snapshots_blocked(2_010, 600));
    // 用户重新键入 "5"：快照只可能是 "5"，而不是 "1235"。
    gate.note_snapshot("5");
    assert_eq!(gate.host_text(), "5");
}

/// 快照被采纳后代理文本随之更新，正常情况下不应触发额外同步。
#[test]
fn accepted_snapshot_keeps_field_and_host_in_step() {
    let mut gate = HostSyncGate::new();
    gate.note_snapshot("ad");
    assert!(!gate.differs("ad"));
    assert!(!gate.pending());
    assert!(!gate.snapshots_blocked(0, 600));
}
