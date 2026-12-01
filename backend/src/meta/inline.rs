//! Markdown 正文引用解析与序列化（D18 定案：标准 Markdown + `linker:` 标题元数据）。
//!
//! 形式：
//!   ![名称](../../视觉设定/Q版设定.png "linker:a=<assetId> v=<versionId> n=名称")
//!   [名称](../../音视频/参考视频.mp4 "linker:a=<assetId>")
//!
//! 设计目标：
//!   - 目标保持普通相对路径 ⇒ 外部编辑器/预览器仍可打开；
//!   - `a` 提供稳定身份，文件移动后仍能解析；
//!   - `v` 省略表示「文件级」引用（打开当前工作文件）；
//!   - 不使用脚本、不依赖远程资源、不引入私有 fenced 块。

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineLink {
    /// 链接目标（原样保留的路径或 URL 文本）
    pub target: String,
    /// 链接显示文字（`[文字]` 或 `![alt]`）
    pub text: String,
    /// 是否为图片形式
    pub is_image: bool,
    /// 标题中是否存在 `linker:` 元数据
    pub is_linker: bool,
    pub asset_id: Option<String>,
    pub version_id: Option<String>,
    pub name: Option<String>,
}

impl InlineLink {
    /// 用于索引的键：优先 asset id，回退相对路径
    pub fn key(&self) -> String {
        match (&self.asset_id, &self.version_id) {
            (Some(a), Some(v)) => format!("{a}|{v}"),
            (Some(a), None) => format!("{a}|"),
            _ => format!("path:{}", self.target),
        }
    }
}

const MARK: &str = "linker:";

/// 解析 Markdown 正文中所有链接/图片，返回带 `linker:` 元数据的条目。
pub fn extract_links(md: &str) -> Vec<InlineLink> {
    let bytes: Vec<char> = md.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let n = bytes.len();
    while i < n {
        // 跳过代码块/行内代码，避免把示例代码里的链接当引用
        if bytes[i] == '`' {
            let fence = count_run(&bytes, i, '`');
            if fence >= 3 {
                // fenced code block：跳到结束围栏
                if let Some(end) = find_fence_end(&bytes, i + fence, fence) {
                    i = end;
                    continue;
                }
                break;
            } else {
                if let Some(end) = find_char(&bytes, i + fence, '`') {
                    i = end + 1;
                    continue;
                }
                i += fence;
                continue;
            }
        }
        let is_image = bytes[i] == '!' && i + 1 < n && bytes[i + 1] == '[';
        if bytes[i] == '[' || is_image {
            let br = if is_image { i + 1 } else { i };
            if let Some((end, link)) = try_parse_link(&bytes, br, is_image) {
                if link.is_linker {
                    out.push(link);
                }
                i = end.max(i + 1);
                continue;
            }
        }
        i += 1;
    }
    out
}

/// 返回 (结束位置, 链接)
fn try_parse_link(c: &[char], open_br: usize, is_image: bool) -> Option<(usize, InlineLink)> {
    let n = c.len();
    // [text]
    let close_text = find_closing(c, open_br + 1, '[', ']')?;
    let text: String = c[open_br + 1..close_text].iter().collect();
    // 必须紧跟 (
    if close_text + 1 >= n || c[close_text + 1] != '(' {
        return None;
    }
    // (target "title")
    let mut j = close_text + 2;
    // target 可能是 <...>、普通不含空格的串，或含空格但以 linker 元数据标题收尾的路径
    let target_start = j;
    let mut target_end = j;
    if j < n && c[j] == '<' {
        if let Some(e) = find_char(c, j + 1, '>') {
            target_end = e + 1;
            j = e + 2;
        }
    } else if let Some((end, tgt, meta)) = split_trailing_linker_title(c, target_start) {
        // 命中两段式解析：路径本身可含空格（如 `文件 (1).png`），title 是紧贴结束 `)` 的元数据
        return Some((
            end,
            InlineLink {
                target: tgt,
                text,
                is_image,
                is_linker: true,
                asset_id: meta.get("a").cloned(),
                version_id: meta.get("v").cloned(),
                name: meta.get("n").cloned(),
            },
        ));
    } else {
        while j < n {
            let ch = c[j];
            if ch == ')' {
                break;
            }
            if ch == ' ' || ch == '\t' || ch == '\n' {
                break;
            }
            j += 1;
        }
        target_end = j;
    }
    let target: String = c[target_start..target_end].iter().collect();
    let target = target.trim_matches(|ch| ch == '<' || ch == '>').to_string();

    // 跳过空白，读 title
    while j < n && (c[j] == ' ' || c[j] == '\t' || c[j] == '\n' || c[j] == '\r') {
        j += 1;
    }
    let mut title = String::new();
    if j < n && (c[j] == '"' || c[j] == '\'' || c[j] == '(') {
        let quote = c[j];
        let closer = if quote == '(' { ')' } else { quote };
        if let Some(e) = find_char(c, j + 1, closer) {
            title = c[j + 1..e].iter().collect();
            j = e + 1;
        }
    }
    // 到右括号
    while j < n && c[j] != ')' {
        j += 1;
    }
    if j >= n {
        return None;
    }
    let end = j + 1;

    let meta = parse_meta(&title);
    let is_linker = meta.is_some();
    let (asset_id, version_id, name) = match meta {
        Some(m) => (
            m.get("a").cloned(),
            m.get("v").cloned(),
            m.get("n").cloned(),
        ),
        None => (None, None, None),
    };
    // 两个分支曾经不同（图片与链接的显示文本处理不一样），合并后只剩同一个结果。
    let display = text.clone();
    Some((
        end,
        InlineLink {
            target,
            text: display,
            is_image,
            is_linker,
            asset_id,
            version_id,
            name,
        },
    ))
}

/// 两段式解析：[目标](以 linker 元数据标题收尾) 的链接，目标本身可含空格。
///
/// 前端 `encodeMarkdownPath` 只还原 `%20` 为字面空格，因此含空格的文件名会形如
/// `[a](dir/文件 (1).png "linker:a=A")`。按空白截断会把 target 截成 `dir/文件`，
/// 随后把 `(1)` 误当标题，`parse_meta` 返回 None ⇒ 整个链接被丢弃（引用凭空消失）。
///
/// 这里从 `(` 之后逐个尝试候选结束 `)`，对每个候选回看是否有以 `linker:` 开头的引号串紧贴其前；
/// 命中即取「`(` 到引号前」为 target。只有命中 linker 元数据才走此路径，
/// 其余情况（普通标题、无标题、无引号）一律回退到标准解析。
fn split_trailing_linker_title(
    c: &[char],
    target_start: usize,
) -> Option<(usize, String, BTreeMap<String, String>)> {
    let n = c.len();
    for close_paren in target_start..n {
        if c[close_paren] != ')' {
            continue;
        }
        // 从 `)` 前跳过空白，取紧贴它的结束引号
        let mut k = close_paren;
        while k > target_start
            && (c[k - 1] == ' ' || c[k - 1] == '\t' || c[k - 1] == '\n' || c[k - 1] == '\r')
        {
            k -= 1;
        }
        if k <= target_start {
            continue;
        }
        let quote = c[k - 1];
        if quote != '"' && quote != '\'' {
            continue;
        }
        let close_quote = k - 1;
        // 向前找同类型的开引号（标题内不再嵌套同类引号）
        let mut open_quote = None;
        let mut m = close_quote;
        while m > target_start {
            m -= 1;
            if c[m] == quote {
                open_quote = Some(m);
                break;
            }
        }
        let Some(open_quote) = open_quote else {
            continue;
        };
        // 标准 Markdown 要求标题与目标之间是空白；不是则不是标题，继续尝试
        if open_quote == target_start || c[open_quote - 1] != ' ' && c[open_quote - 1] != '\t' {
            continue;
        }
        let title: String = c[open_quote + 1..close_quote].iter().collect();
        let Some(meta) = parse_meta(&title) else {
            continue;
        };
        let target: String = c[target_start..open_quote].iter().collect();
        let target = target.trim().to_string();
        if target.is_empty() {
            continue;
        }
        return Some((close_paren + 1, target, meta));
    }
    None
}

/// 解析 `linker:a=... v=... n=...` 前缀的标题串。
fn parse_meta(title: &str) -> Option<BTreeMap<String, String>> {
    let t = title.trim();
    let rest = t.strip_prefix(MARK)?;
    let mut m = BTreeMap::new();
    let mut key: Option<String> = None;
    let mut val = String::new();
    let push = |k: &Option<String>, v: &mut String, m: &mut BTreeMap<String, String>| {
        if let Some(kk) = k {
            if !v.trim().is_empty() {
                m.insert(kk.clone(), v.trim().to_string());
            }
        }
        v.clear();
    };
    for tok in rest.split_whitespace() {
        match tok.split_once('=') {
            Some((k, v)) if !k.is_empty() => {
                push(&key, &mut val, &mut m);
                key = Some(k.to_string());
                val = v.to_string();
            }
            _ => {
                // 值中含空格（例如 n=名字 带空格），续接到当前值
                if key.is_some() {
                    if !val.is_empty() {
                        val.push(' ');
                    }
                    val.push_str(tok);
                }
            }
        }
    }
    push(&key, &mut val, &mut m);
    Some(m)
}

/// 生成 `linker:` 标题串。
pub fn build_title(asset_id: &str, version_id: Option<&str>, name: Option<&str>) -> String {
    let mut s = format!("{MARK}a={asset_id}");
    if let Some(v) = version_id {
        s.push_str(&format!(" v={v}"));
    }
    if let Some(n) = name {
        let clean = n.replace(['"', '\n', '\r'], " ").trim().to_string();
        if !clean.is_empty() {
            s.push_str(&format!(" n={clean}"));
        }
    }
    s
}

/// 生成一段可直接插入正文的 Markdown 引用。
pub fn build_markdown(
    rel_target: &str,
    asset_id: &str,
    version_id: Option<&str>,
    name: Option<&str>,
    is_image: bool,
) -> String {
    let display = name.unwrap_or_else(|| {
        rel_target
            .rsplit('/')
            .next()
            .unwrap_or(rel_target)
    });
    let title = build_title(asset_id, version_id, name);
    let target = escape_target(rel_target);
    if is_image {
        format!("![{display}]({target} \"{title}\")")
    } else {
        format!("[{display}]({target} \"{title}\")")
    }
}

/// 目标路径中含空格或括号时用尖括号包裹，保持 Markdown 兼容。
fn escape_target(t: &str) -> String {
    if t.contains(' ') || t.contains('(') || t.contains(')') {
        format!("<{t}>")
    } else {
        t.to_string()
    }
}

fn count_run(c: &[char], start: usize, ch: char) -> usize {
    let mut n = 0;
    let mut i = start;
    while i < c.len() && c[i] == ch {
        n += 1;
        i += 1;
    }
    n
}

fn find_char(c: &[char], from: usize, ch: char) -> Option<usize> {
    (from..c.len()).find(|&i| c[i] == ch)
}

/// 找到长度 >= fence 的结束围栏行
fn find_fence_end(c: &[char], from: usize, fence: usize) -> Option<usize> {
    let mut i = from;
    while i < c.len() {
        if c[i] == '`' {
            let run = count_run(c, i, '`');
            // 结束围栏必须位于行首（前面只有空白）
            let mut k = i;
            let mut line_start = true;
            while k > 0 && c[k - 1] != '\n' {
                if c[k - 1] != ' ' && c[k - 1] != '\t' && c[k - 1] != '\r' {
                    line_start = false;
                    break;
                }
                k -= 1;
            }
            if line_start && run >= fence {
                let mut end = i + run;
                while end < c.len() && c[end] != '\n' {
                    end += 1;
                }
                return Some(end);
            }
            i += run;
            continue;
        }
        i += 1;
    }
    None
}

/// 找到匹配的右括号（考虑嵌套）
fn find_closing(c: &[char], from: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 1;
    let mut i = from;
    while i < c.len() {
        if c[i] == open {
            depth += 1;
        } else if c[i] == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_plain_relative_link_without_metadata() {
        let md = "见 [参考](../../a/b.md) 说明";
        let links = extract_links(md);
        // 无 linker: 元数据 ⇒ 不进入引用索引
        assert!(links.is_empty());
    }

    #[test]
    fn extracts_linker_image_with_version() {
        let md = r#"正文 ![Q版](../../视觉设定/Q版设定.png "linker:a=AAA v=BBB n=Q版设定") 结束"#;
        let links = extract_links(md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].asset_id.as_deref(), Some("AAA"));
        assert_eq!(links[0].version_id.as_deref(), Some("BBB"));
        assert_eq!(links[0].target, "../../视觉设定/Q版设定.png");
        assert!(links[0].is_image);
        assert!(links[0].is_linker);
        assert_eq!(links[0].name.as_deref(), Some("Q版设定"));
    }

    #[test]
    fn file_level_reference_has_no_version() {
        let md = r#"[视频](../../音视频/参考视频.mp4 "linker:a=CCC")"#;
        let links = extract_links(md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].asset_id.as_deref(), Some("CCC"));
        assert!(links[0].version_id.is_none());
        assert!(!links[0].is_image);
    }

    #[test]
    fn multiple_and_repeated_links() {
        let md = r#"A ![x](a.png "linker:a=A1 v=V1") B [y](b.md "linker:a=B1") C [z](a.png "linker:a=A1 v=V1")"#;
        let links = extract_links(md);
        assert_eq!(links.len(), 3);
        assert_eq!(links[0].key(), "A1|V1");
        assert_eq!(links[2].key(), links[0].key());
    }

    #[test]
    fn ignores_links_inside_fenced_code() {
        let md = "```\n![x](a.png \"linker:a=ZZZ\")\n```\n![real](b.png \"linker:a=REAL\")";
        let links = extract_links(md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].asset_id.as_deref(), Some("REAL"));
    }

    #[test]
    fn ignores_links_inside_inline_code() {
        let md = "示例 `[x](a.md \"linker:a=NO\")` 和 [y](b.md \"linker:a=YES\")";
        let links = extract_links(md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].asset_id.as_deref(), Some("YES"));
    }

    #[test]
    fn build_then_parse_roundtrip() {
        let md = build_markdown("视觉设定/Q版 设定.png", "A1", Some("V1"), Some("Q版设定"), true);
        assert!(md.contains("linker:a=A1"));
        let links = extract_links(&md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].asset_id.as_deref(), Some("A1"));
        assert_eq!(links[0].version_id.as_deref(), Some("V1"));
        assert_eq!(links[0].name.as_deref(), Some("Q版设定"));
        // 有空格的目标用尖括号，仍可解析
        assert_eq!(links[0].target, "视觉设定/Q版 设定.png");
    }

    #[test]
    fn name_with_spaces_roundtrips() {
        let t = build_title("A", None, Some("我的 参考 图"));
        let m = parse_meta(&t).unwrap();
        assert_eq!(m.get("n").unwrap(), "我的 参考 图");
        assert_eq!(m.get("a").unwrap(), "A");
    }

    #[test]
    fn missing_target_is_still_parsed() {
        let md = r#"![丢失的图](gone/none.png "linker:a=DEAD n=丢失的图")"#;
        let links = extract_links(md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].asset_id.as_deref(), Some("DEAD"));
        assert_eq!(links[0].name.as_deref(), Some("丢失的图"));
    }

    #[test]
    fn ordinary_markdown_stays_valid() {
        // 标准 Markdown：无 title、有 title 但非 linker:、引用式链接
        for md in [
            "[a](b.md)",
            "[a](b.md \"普通标题\")",
            "![i](p.png)",
            "[ref][r]",
            "> 引用块 [x](y.md)",
            "- 列表 [z](w.md)",
        ] {
            for l in extract_links(md) {
                assert!(!l.is_linker, "unexpected linker metadata in {md}");
            }
        }
    }

    #[test]
    fn escaped_parens_in_target() {
        let md = r#"[a](dir/文件 (1).png "linker:a=A")"#;
        let links = extract_links(md);
        // 目标含空格：两段式解析取到完整 target 与元数据
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "dir/文件 (1).png");
        assert_eq!(links[0].asset_id.as_deref(), Some("A"));
    }

    #[test]
    fn escaped_parens_target_carries_version() {
        let md = r#"[a](dir/文件 (1).png "linker:a=A v=V")"#;
        let links = extract_links(md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "dir/文件 (1).png");
        assert_eq!(links[0].asset_id.as_deref(), Some("A"));
        assert_eq!(links[0].version_id.as_deref(), Some("V"));
    }

    #[test]
    fn angle_bracket_target_with_spaces() {
        let md = r#"[a](<dir/my file.png> "linker:a=A")"#;
        let links = extract_links(md);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "dir/my file.png");
    }
}
