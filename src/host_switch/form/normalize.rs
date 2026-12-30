use crate::host_switch::target::parse_ssh_target;
use crate::host_switch::HostForm;
use crate::hosts::{AuthMode, SshConfig};
use crate::i18n::t;

/// 归一后的 SSH 表单字段（去掉协议头 / 拆端口 / 补默认值）。
#[derive(Debug)]
pub(super) struct Normalized {
    pub(super) label: String,
    pub(super) destination: String,
    pub(super) port: u16,
    pub(super) user: Option<String>,
    pub(super) identity_files: Vec<String>,
    pub(super) certificate_files: Vec<String>,
    pub(super) proxy_jump: String,
    pub(super) extra_options: String,
    pub(super) auth: AuthMode,
    pub(super) timeout_secs: u64,
    pub(super) remote_socket: String,
}

fn split_lines(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// 把表单里的原始字符串归一成可校验的 SSH 参数。
pub(super) fn normalize(form: &HostForm) -> Result<Normalized, String> {
    let parsed = parse_ssh_target(&form.destination);
    let destination = parsed.destination.trim().to_string();
    if destination.is_empty() {
        return Err(t("SSH target cannot be empty"));
    }
    let raw_port = parsed
        .port
        .map(|p| p.to_string())
        .unwrap_or_else(|| form.port.trim().to_string());
    let port: u16 = match raw_port.as_str() {
        "" => 22,
        raw => raw.parse().map_err(|_| t("SSH port must be a number"))?,
    };
    let mut identity_files = split_lines(&form.identity_file);
    if identity_files.is_empty() {
        if let Some(identity) = parsed.identity {
            let identity = identity.trim();
            if !identity.is_empty() {
                identity_files.push(identity.to_string());
            }
        }
    }
    let user = form.user.trim();
    let user = (!user.is_empty()).then(|| user.to_string());
    let certificate_files = split_lines(&form.certificate_files);
    let proxy_jump = form.proxy_jump.trim().to_string();
    let extra_options = form.extra_options.trim().to_string();
    let timeout_secs: u64 = match form.timeout.trim() {
        "" => 8,
        raw => raw
            .parse()
            .map_err(|_| t("Connection timeout must be between 1 and 60 seconds"))?,
    };
    if !(1..=60).contains(&timeout_secs) {
        return Err(t("Connection timeout must be between 1 and 60 seconds"));
    }
    let remote_socket = if form.remote_socket.trim().is_empty() {
        "/var/run/docker.sock".to_string()
    } else {
        form.remote_socket.trim().to_string()
    };
    let label = {
        let raw = form.label.trim();
        if raw.is_empty() {
            default_label(&destination)
        } else {
            raw.to_string()
        }
    };
    Ok(Normalized {
        label,
        destination,
        port,
        user,
        identity_files,
        certificate_files,
        proxy_jump,
        extra_options,
        auth: form.auth,
        timeout_secs,
        remote_socket,
    })
}

pub(super) fn apply_normalized(ssh: &mut SshConfig, n: &Normalized) {
    ssh.destination = n.destination.clone();
    // 旧表单默认 22 的含义是「不覆盖 ssh config 的端口」，None 才是继承。
    ssh.port = (n.port != 22).then_some(n.port);
    ssh.user = n.user.clone();
    ssh.identity_files = n.identity_files.clone();
    ssh.certificate_files = n.certificate_files.clone();
    ssh.proxy_jump = n.proxy_jump.clone();
    ssh.extra_options = n.extra_options.clone();
    ssh.auth = n.auth;
    ssh.connect_timeout_secs = n.timeout_secs;
    ssh.remote_socket = n.remote_socket.clone();
}

/// 名称为空时从目标推导一个可读名称：`deploy@10.0.0.5:2222` → `10.0.0.5`。
fn default_label(destination: &str) -> String {
    let host = destination.rsplit('@').next().unwrap_or(destination);
    // 方括号 IPv6 先取 [...] 内部，再按冒号截端口；普通主机名直接截端口。
    let short = if let Some(open) = host.find('[') {
        let inner = &host[open + 1..];
        inner.split(']').next().unwrap_or(inner)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    // 未加括号的 IPv6（root@::1）会被冒号截成空串：此时保留完整目标。
    let host = if short.trim_matches('.').is_empty() {
        host
    } else {
        short
    };
    let host = host.trim_matches('.').trim();
    if host.is_empty() {
        "SSH".to_string()
    } else {
        host.chars().take(64).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_falls_back_to_target_host() {
        assert_eq!(default_label("deploy@10.0.0.5:2222"), "10.0.0.5");
        assert_eq!(default_label("root@[::1]:22"), "::1");
        assert_eq!(default_label("prod-web"), "prod-web");
        assert_eq!(default_label("@"), "SSH");
    }

    #[test]
    fn normalize_parses_pasted_command() {
        let form = HostForm {
            destination: "ssh -p 2222 deploy@10.0.0.5".into(),
            label: String::new(),
            ..Default::default()
        };
        let n = normalize(&form).unwrap();
        assert_eq!(n.destination, "deploy@10.0.0.5");
        assert_eq!(n.port, 2222);
        assert_eq!(n.label, "10.0.0.5");
        assert_eq!(n.remote_socket, "/var/run/docker.sock");
    }

    #[test]
    fn form_port_wins_over_default_but_not_over_explicit_target_port() {
        let form = HostForm {
            destination: "deploy@10.0.0.5".into(),
            port: "2200".into(),
            ..Default::default()
        };
        assert_eq!(normalize(&form).unwrap().port, 2200);
        let form = HostForm {
            destination: "deploy@10.0.0.5:2211".into(),
            port: "2200".into(),
            ..Default::default()
        };
        assert_eq!(normalize(&form).unwrap().port, 2211);
    }

    #[test]
    fn empty_target_is_rejected() {
        let form = HostForm {
            destination: "  ".into(),
            ..Default::default()
        };
        assert_eq!(
            normalize(&form).unwrap_err(),
            t("SSH target cannot be empty")
        );
    }
}
