use crate::models::SshPromptView;

pub(super) fn prompt_view(host_label: &str, prompt: &str) -> SshPromptView {
    let lower = prompt.to_ascii_lowercase();
    let input_label = if lower.contains("passphrase") {
        crate::i18n::t("Key passphrase")
    } else if is_otp_prompt(&lower) {
        crate::i18n::t("Verification code")
    } else {
        crate::i18n::t("Password")
    };
    let message = if host_label.trim().is_empty() {
        prompt.to_string()
    } else {
        format!("{} · {}", host_label.trim(), prompt)
    };
    SshPromptView {
        title: crate::i18n::t("Authentication required"),
        message,
        detail: String::new(),
        input_label,
        confirm_label: crate::i18n::t("Connect"),
        cancel_label: crate::i18n::t("Cancel"),
        show_input: true,
        mask_input: true,
    }
}

fn is_otp_prompt(lower: &str) -> bool {
    [
        "verification code",
        "one-time",
        "one time",
        "otp",
        "challenge",
        "passcode",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// prompt 缓存分类：密码/口令可按主机缓存（仅会话内），OTP/验证码不缓存。
pub(super) fn prompt_class(prompt: &str) -> (String, bool) {
    let lower = prompt.trim().to_ascii_lowercase();
    if is_otp_prompt(&lower) {
        return (format!("otp:{lower}"), false);
    }
    let cacheable = true;
    (lower, cacheable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_otp_prompts_as_non_cacheable() {
        let (key, cacheable) = prompt_class("Verification code:");
        assert!(key.starts_with("otp:"));
        assert!(!cacheable);
        let (_, cacheable) = prompt_class("deploy@host's password:");
        assert!(cacheable);
    }

    #[test]
    fn prompt_view_uses_host_and_prompt() {
        let view = prompt_view("Prod", "deploy@host's password:");
        assert!(view.show_input);
        assert!(view.mask_input);
        assert!(view.message.contains("Prod"));
        assert!(view.message.contains("password"));
    }
}
