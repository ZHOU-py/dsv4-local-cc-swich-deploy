//! Coalesce session messages for Anthropic-compatible HTTP APIs.
//!
//! Some gateways (e.g. DeepSeek's `/anthropic` shim) require that an `assistant`
//! message containing `tool_use` blocks be followed by a **single** `user`
//! message whose `content` array carries **all** corresponding `tool_result`
//! blocks. Our session layer records one persisted [`ConversationMessage`] per
//! tool execution (`MessageRole::Tool` with a single `ToolResult`), which maps
//! to multiple consecutive `user` turns after `convert_messages` — valid on
//! Anthropic proper but rejected by stricter shims. Merging adjacent singleton
//! tool-result messages fixes the wire format without changing on-disk session
//! layout (coalescing happens only when building API requests).

use crate::session::{ContentBlock, ConversationMessage, MessageRole};

#[must_use]
pub fn coalesce_adjacent_tool_result_messages(
    messages: &[ConversationMessage],
) -> Vec<ConversationMessage> {
    let mut out = Vec::with_capacity(messages.len());
    let mut i = 0usize;
    while i < messages.len() {
        let message = &messages[i];
        if is_singleton_tool_result(message) {
            let mut merged_blocks = vec![message.blocks[0].clone()];
            let mut j = i + 1;
            while j < messages.len() && is_singleton_tool_result(&messages[j]) {
                merged_blocks.push(messages[j].blocks[0].clone());
                j += 1;
            }
            if j > i + 1 {
                out.push(ConversationMessage {
                    role: MessageRole::Tool,
                    blocks: merged_blocks,
                    usage: None,
                });
            } else {
                out.push(message.clone());
            }
            i = j;
        } else {
            out.push(message.clone());
            i += 1;
        }
    }
    out
}

fn is_singleton_tool_result(message: &ConversationMessage) -> bool {
    message.role == MessageRole::Tool
        && message.blocks.len() == 1
        && matches!(message.blocks[0], ContentBlock::ToolResult { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{ContentBlock, ConversationMessage, MessageRole};

    fn tr(id: &str, name: &str, output: &str) -> ConversationMessage {
        ConversationMessage::tool_result(id, name, output, false)
    }

    #[test]
    fn coalesce_three_adjacent_singleton_tool_results() {
        let messages = vec![
            ConversationMessage::user_text("hi"),
            ConversationMessage::assistant(vec![
                ContentBlock::ToolUse {
                    id: "call_1".into(),
                    name: "read_file".into(),
                    input: "{}".into(),
                },
                ContentBlock::ToolUse {
                    id: "call_2".into(),
                    name: "read_file".into(),
                    input: "{}".into(),
                },
                ContentBlock::ToolUse {
                    id: "call_3".into(),
                    name: "read_file".into(),
                    input: "{}".into(),
                },
            ]),
            tr("call_1", "read_file", "a"),
            tr("call_2", "read_file", "b"),
            tr("call_3", "read_file", "c"),
        ];
        let got = coalesce_adjacent_tool_result_messages(&messages);
        assert_eq!(got.len(), 3, "user + assistant + one merged tool message");
        assert_eq!(got[2].role, MessageRole::Tool);
        assert_eq!(got[2].blocks.len(), 3);
    }

    #[test]
    fn does_not_merge_when_separated_by_user_text() {
        let messages = vec![
            tr("call_1", "read_file", "a"),
            ConversationMessage::user_text("interrupt"),
            tr("call_2", "read_file", "b"),
        ];
        let got = coalesce_adjacent_tool_result_messages(&messages);
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn does_not_merge_multi_block_tool_message() {
        let multi = ConversationMessage {
            role: MessageRole::Tool,
            blocks: vec![
                ContentBlock::ToolResult {
                    tool_use_id: "a".into(),
                    tool_name: "read_file".into(),
                    output: "1".into(),
                    is_error: false,
                },
                ContentBlock::ToolResult {
                    tool_use_id: "b".into(),
                    tool_name: "read_file".into(),
                    output: "2".into(),
                    is_error: false,
                },
            ],
            usage: None,
        };
        let messages = vec![tr("call_1", "read_file", "x"), multi.clone()];
        let got = coalesce_adjacent_tool_result_messages(&messages);
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].blocks.len(), 2);
    }
}
