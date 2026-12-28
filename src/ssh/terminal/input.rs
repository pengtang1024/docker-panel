//! 终端键盘/粘贴编码：Slint KeyEvent.text + 修饰键 → PTY 字节。

use super::manager::{app_cursor_keys, bracketed_paste};

/// 鼠标滚轮像素增量 → 终端回滚行数（向上滚为正，1 格约 3 行）。
pub fn wheel_lines(delta_px: i32) -> i32 {
    if delta_px == 0 {
        return 0;
    }
    let magnitude = delta_px.unsigned_abs().div_ceil(20) as i32;
    if delta_px > 0 {
        magnitude
    } else {
        -magnitude
    }
}

/// 把一次按键编码为终端字节（文本、控制字符或 xterm 转义序列）。
pub fn encode_key(text: &str, ctrl: bool, alt: bool, shift: bool) -> Vec<u8> {
    let _ = shift;
    let mut out = Vec::new();
    if text.is_empty() {
        return out;
    }
    if let Some(sequence) = special_key(text, app_cursor_keys()) {
        if alt {
            out.push(0x1b);
        }
        out.extend_from_slice(&sequence);
        return out;
    }
    if alt {
        out.push(0x1b);
    }
    if ctrl {
        for ch in text.chars() {
            let code = ch.to_ascii_lowercase() as u8;
            match code {
                b'a'..=b'z' => out.push(code - b'a' + 1),
                b'@' => out.push(0),
                b'[' => out.push(0x1b),
                b'\\' => out.push(0x1c),
                b']' => out.push(0x1d),
                b'^' => out.push(0x1e),
                b'_' => out.push(0x1f),
                b'?' => out.push(0x7f),
                b' ' => out.push(0),
                _ => out.extend_from_slice(ch.to_string().as_bytes()),
            }
        }
    } else {
        out.extend_from_slice(text.as_bytes());
    }
    out
}

/// 剪贴板文本：归一换行；远端开启 bracketed paste 时加包裹序列。
pub fn paste_bytes(text: &str) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed_paste() {
        let mut out = Vec::with_capacity(normalized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(normalized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normalized.into_bytes()
    }
}

fn special_key(text: &str, application: bool) -> Option<Vec<u8>> {
    let arrow = |c: u8| -> Vec<u8> {
        if application {
            vec![0x1b, b'O', c]
        } else {
            vec![0x1b, b'[', c]
        }
    };
    let bytes = match text {
        "\u{0008}" => vec![0x7f],
        "\u{0009}" => vec![0x09],
        "\u{000a}" => vec![0x0d],
        "\u{001b}" => vec![0x1b],
        "\u{007f}" => b"\x1b[3~".to_vec(),
        "\u{0019}" => b"\x1b[Z".to_vec(),
        "\u{F700}" => arrow(b'A'),
        "\u{F701}" => arrow(b'B'),
        "\u{F702}" => arrow(b'D'),
        "\u{F703}" => arrow(b'C'),
        "\u{F704}" => b"\x1bOP".to_vec(),
        "\u{F705}" => b"\x1bOQ".to_vec(),
        "\u{F706}" => b"\x1bOR".to_vec(),
        "\u{F707}" => b"\x1bOS".to_vec(),
        "\u{F708}" => b"\x1b[15~".to_vec(),
        "\u{F709}" => b"\x1b[17~".to_vec(),
        "\u{F70A}" => b"\x1b[18~".to_vec(),
        "\u{F70B}" => b"\x1b[19~".to_vec(),
        "\u{F70C}" => b"\x1b[20~".to_vec(),
        "\u{F70D}" => b"\x1b[21~".to_vec(),
        "\u{F70E}" => b"\x1b[23~".to_vec(),
        "\u{F70F}" => b"\x1b[24~".to_vec(),
        "\u{F727}" => b"\x1b[2~".to_vec(),
        "\u{F729}" => b"\x1b[H".to_vec(),
        "\u{F72B}" => b"\x1b[F".to_vec(),
        "\u{F72C}" => b"\x1b[5~".to_vec(),
        "\u{F72D}" => b"\x1b[6~".to_vec(),
        _ => return None,
    };
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_and_control() {
        assert_eq!(encode_key("a", false, false, false), vec![b'a']);
        assert_eq!(encode_key("c", true, false, false), vec![3]);
        assert_eq!(encode_key("c", true, true, false), vec![0x1b, 3]);
    }

    #[test]
    fn special_keys() {
        assert_eq!(encode_key("\u{000a}", false, false, false), vec![0x0d]);
        assert_eq!(encode_key("\u{0008}", false, false, false), vec![0x7f]);
        assert_eq!(
            encode_key("\u{F700}", false, false, false),
            b"\x1b[A".to_vec()
        );
    }

    #[test]
    fn wheel_delta_to_lines() {
        assert_eq!(wheel_lines(0), 0);
        assert_eq!(wheel_lines(60), 3);
        assert_eq!(wheel_lines(-60), -3);
        assert_eq!(wheel_lines(5), 1);
        assert_eq!(wheel_lines(-5), -1);
    }
}
