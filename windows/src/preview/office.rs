//! Office (DOCX / PPTX) editing session with ZIP validation, first-write backup to
//! `%LOCALAPPDATA%\Rio\Backups\`, SHA-256 disk conflict detection, and safe writeback.
//! Mirrors `Sources/Rain/Preview/OfficeSession.swift`.

use crate::core::fingerprint::FileFingerprint;
use crate::core::prefs::Preferences;
use crate::core::text_file::write_bytes_safely;
use crate::preview::policy::{html_document, INTERACTIVE_CSP, OFFICE_EDITOR_CSP};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::fs;
use std::path::{Path, PathBuf};

const ZIP_SIGNATURE: &[u8; 4] = b"PK\x03\x04";

#[derive(Debug, Clone)]
pub struct OfficeSession {
    pub path: PathBuf,
    initial_backup_source: Option<Vec<u8>>,
    base_fingerprint: Option<FileFingerprint>,
    pub backup: Option<PathBuf>,
    pub saved_version: u64,
    pub latest_version: u64,
    pub message: String,
    pub failed: bool,
    pub conflict: bool,
}

impl OfficeSession {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            initial_backup_source: None,
            base_fingerprint: None,
            backup: None,
            saved_version: 0,
            latest_version: 0,
            message: String::new(),
            failed: false,
            conflict: false,
        }
    }

    pub fn format(&self) -> &'static str {
        let is_ppt = self
            .path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase().starts_with("ppt"))
            .unwrap_or(false);
        if is_ppt {
            "pptx"
        } else {
            "docx"
        }
    }

    pub fn dirty(&self) -> bool {
        self.latest_version > self.saved_version
    }

    /// Read the DOCX/PPTX archive, record its SHA-256 baseline, and build the host HTML
    /// consumed by `OfficeEditor/main.js`.
    pub fn prepare_host_html(&mut self) -> Result<String, String> {
        let original = fs::read(&self.path).map_err(|e| e.to_string())?;
        if !original.starts_with(ZIP_SIGNATURE) {
            self.failed = true;
            self.message = "无法编辑，请检查文件格式、加密状态和读取权限".into();
            return Err(self.message.clone());
        }
        self.base_fingerprint = Some(FileFingerprint::of_bytes(&original));
        let encoded = BASE64.encode(&original);
        self.initial_backup_source = Some(original);
        self.message = "正在载入可编辑文本…".into();
        self.failed = false;

        let body = format!(
            r#"<div hidden id="data" data-format="{}">{}</div>"#,
            self.format(),
            encoded
        );
        Ok(html_document(OFFICE_EDITOR_CSP, "", &body))
    }

    /// Handle an incoming JSON event from `OfficeEditor/main.js` (via the WebView2 shim).
    pub fn handle_message(&mut self, event: &serde_json::Value) {
        if let Some(err) = event.get("error").and_then(|v| v.as_str()) {
            self.failed = true;
            self.message = err.to_string();
            return;
        }
        if event.get("ready").is_some() {
            self.failed = false;
            self.message = "自动保存已开启".into();
            return;
        }
        if let Some(synced) = event.get("synced").and_then(|v| v.as_u64()) {
            if synced >= self.latest_version {
                self.saved_version = self.saved_version.max(synced);
                self.message = if self.dirty() {
                    "待保存".into()
                } else {
                    "已自动保存".into()
                };
            }
            return;
        }
        let Some(version) = event.get("version").and_then(|v| v.as_u64()) else {
            return;
        };
        if version <= self.saved_version {
            return;
        }
        self.latest_version = self.latest_version.max(version);
        if self.conflict {
            return;
        }
        let Some(encoded) = event.get("data").and_then(|v| v.as_str()) else {
            self.message = "待保存".into();
            return;
        };
        self.save_encoded_payload(version, encoded, None);
    }

    pub fn save_encoded_payload(
        &mut self,
        version: u64,
        encoded_base64: &str,
        backup_override: Option<&Path>,
    ) {
        let Some(expected_hash) = self.base_fingerprint.as_ref() else {
            return;
        };
        let Ok(bytes) = BASE64.decode(encoded_base64) else {
            self.failed = true;
            self.message = "保存失败，按 Ctrl+S 重试".into();
            return;
        };
        if !bytes.starts_with(ZIP_SIGNATURE) {
            self.failed = true;
            self.message = "保存失败：输出文档结构无效".into();
            return;
        }
        if FileFingerprint::of_path(&self.path).as_ref() != Some(expected_hash) {
            self.conflict = true;
            self.failed = true;
            self.message = "磁盘文件已更改，自动保存暂停".into();
            return;
        }

        if self.backup.is_none() {
            let root = backup_override
                .map(Path::to_path_buf)
                .or_else(Preferences::backup_root);
            if let Some(root) = root {
                let folder = root.join(uuid::Uuid::new_v4().to_string());
                if fs::create_dir_all(&folder).is_ok() {
                    let name = self
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("document.docx");
                    let backup_path = folder.join(name);
                    let src = self
                        .initial_backup_source
                        .as_deref()
                        .map(|b| b.to_vec())
                        .or_else(|| fs::read(&self.path).ok());
                    if let Some(orig) = src {
                        if fs::write(&backup_path, orig).is_ok() {
                            self.backup = Some(backup_path);
                        }
                    }
                }
            }
        }

        match write_bytes_safely(&self.path, &bytes) {
            Ok(()) => {
                self.initial_backup_source = None;
                self.base_fingerprint = Some(FileFingerprint::of_bytes(&bytes));
                self.saved_version = version;
                self.failed = false;
                self.message = if self.dirty() {
                    "待保存".into()
                } else {
                    "已自动保存".into()
                };
            }
            Err(_) => {
                self.failed = true;
                self.message = "保存失败，按 Ctrl+S 重试".into();
            }
        }
    }

    pub fn check_external_change(&mut self, exists: bool) {
        if !exists {
            self.conflict = true;
            self.failed = true;
            self.message = "磁盘文件已移除或变更，已暂停自动保存".into();
            return;
        }
        if let Some(expected) = &self.base_fingerprint {
            if FileFingerprint::of_path(&self.path).as_ref() != Some(expected) {
                self.conflict = true;
                self.failed = true;
                self.message = "磁盘文件已变更，已暂停自动保存".into();
            }
        }
    }
}

/// Build an offline, read-only multi-sheet dark spreadsheet viewer HTML for `.xlsx` files.
/// Uses the browser's built-in `DecompressionStream('deflate-raw')` + `DOMParser` with zero network access.
pub fn prepare_xlsx_preview_html(path: &Path) -> Result<String, String> {
    let original = fs::read(path).map_err(|e| e.to_string())?;
    if !original.starts_with(ZIP_SIGNATURE) {
        return Err("无效的 XLSX 压缩包格式".into());
    }
    let encoded = BASE64.encode(&original);
    let body = format!(
        r#"<style>
*{{box-sizing:border-box}}
html,body{{margin:0;height:100%;background:#1d1f23;color:#dce0e5;font:13.5px/1.5 "Segoe UI Variable",system-ui,sans-serif;display:flex;flex-direction:column;overflow:hidden}}
#tabs{{display:flex;align-items:center;gap:6px;padding:6px 12px;background:#1a1c20;border-bottom:1px solid #303339;flex-shrink:0;overflow-x:auto}}
.tab{{padding:4px 12px;border-radius:5px;border:none;background:transparent;color:#a4abb6;cursor:pointer;font-size:13px;white-space:nowrap}}
.tab:hover{{background:#2a2e35;color:#dce0e5}}
.tab.active{{background:#2c394c;color:#dce0e5;font-weight:500}}
#wrap{{flex:1;overflow:auto;padding:12px}}
table{{border-collapse:collapse;min-width:100%;background:#1d1f23}}
th,td{{border:1px solid #303339;padding:6px 12px;text-align:left;white-space:pre-wrap;max-width:360px}}
th{{background:#242830;color:#91b6f0;font-weight:600;position:sticky;top:0;z-index:1}}
tr:nth-child(even) td{{background:#21242a}}
.num{{text-align:right;font-variant-numeric:tabular-nums}}
.rn{{background:#1a1c20!important;color:#858e9c;text-align:right;width:44px;user-select:none}}
#msg{{padding:24px;color:#a4abb6}}
</style>
<div id="tabs"></div>
<div id="wrap"><div id="msg">正在解析 Excel 工作表…</div></div>
<div hidden id="xlsx-b64">{encoded}</div>
<script>
(async function(){{
  const tabsEl = document.getElementById('tabs');
  const wrapEl = document.getElementById('wrap');
  function fail(m){{ wrapEl.innerHTML = '<div id="msg">' + m + '</div>'; }}
  try {{
    const b64 = document.getElementById('xlsx-b64').textContent.trim();
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const dv = new DataView(bytes.buffer);
    let eocd = bytes.length - 22;
    while (eocd >= 0 && dv.getUint32(eocd, true) !== 0x06054b50) eocd--;
    if (eocd < 0) return fail('无法读取 XLSX 目录');
    const count = dv.getUint16(eocd + 10, true);
    let off = dv.getUint32(eocd + 16, true);
    const dec = new TextDecoder();
    const entries = new Map();
    for (let i = 0; i < count; i++) {{
      if (dv.getUint32(off, true) !== 0x02014b50) break;
      const method = dv.getUint16(off + 10, true);
      const compSize = dv.getUint32(off + 20, true);
      const nameLen = dv.getUint16(off + 28, true);
      const extraLen = dv.getUint16(off + 30, true);
      const commentLen = dv.getUint16(off + 32, true);
      const localOff = dv.getUint32(off + 42, true);
      const name = dec.decode(bytes.subarray(off + 46, off + 46 + nameLen));
      entries.set(name, {{ method, compSize, localOff }});
      off += 46 + nameLen + extraLen + commentLen;
    }}
    async function readText(name) {{
      const e = entries.get(name);
      if (!e) return null;
      const nl = dv.getUint16(e.localOff + 26, true);
      const el = dv.getUint16(e.localOff + 28, true);
      const start = e.localOff + 30 + nl + el;
      const raw = bytes.subarray(start, start + e.compSize);
      if (e.method === 0) return dec.decode(raw);
      if (e.method === 8) {{
        const ds = new DecompressionStream('deflate-raw');
        const w = ds.writable.getWriter();
        w.write(raw); w.close();
        const buf = await new Response(ds.readable).arrayBuffer();
        return dec.decode(buf);
      }}
      return null;
    }}
    const parser = new DOMParser();
    const shared = [];
    const ssXml = await readText('xl/sharedStrings.xml');
    if (ssXml) {{
      const doc = parser.parseFromString(ssXml, 'application/xml');
      for (const si of doc.getElementsByTagNameNS('*', 'si')) {{
        let s = '';
        for (const t of si.getElementsByTagNameNS('*', 't')) s += t.textContent || '';
        shared.push(s);
      }}
    }}
    const wbXml = await readText('xl/workbook.xml');
    const relsXml = await readText('xl/_rels/workbook.xml.rels');
    const relMap = new Map();
    if (relsXml) {{
      const rdoc = parser.parseFromString(relsXml, 'application/xml');
      for (const r of rdoc.getElementsByTagNameNS('*', 'Relationship')) {{
        relMap.set(r.getAttribute('Id'), r.getAttribute('Target'));
      }}
    }}
    const sheets = [];
    if (wbXml) {{
      const wdoc = parser.parseFromString(wbXml, 'application/xml');
      for (const sh of wdoc.getElementsByTagNameNS('*', 'sheet')) {{
        const name = sh.getAttribute('name') || ('Sheet ' + (sheets.length + 1));
        const rid = sh.getAttribute('r:id') || Array.from(sh.attributes).find(a => a.localName === 'id')?.value;
        let target = relMap.get(rid) || ('worksheets/sheet' + (sheets.length + 1) + '.xml');
        target = target.replace(/^\/+/, '');
        if (!target.startsWith('xl/')) target = 'xl/' + target;
        sheets.push({{ name, target }});
      }}
    }}
    if (!sheets.length) return fail('未找到可显示的工作表');
    function colIdx(ref) {{
      const m = /^([A-Z]+)/i.exec(ref || '');
      if (!m) return 0;
      let n = 0;
      for (const ch of m[1].toUpperCase()) n = n * 26 + (ch.charCodeAt(0) - 64);
      return n - 1;
    }}
    function colName(idx) {{
      let s = '', n = idx + 1;
      while (n > 0) {{ const r = (n - 1) % 26; s = String.fromCharCode(65 + r) + s; n = Math.floor((n - 1) / 26); }}
      return s;
    }}
    async function showSheet(idx) {{
      Array.from(tabsEl.children).forEach((b, i) => b.classList.toggle('active', i === idx));
      const xml = await readText(sheets[idx].target);
      if (!xml) return fail('无法读取工作表内容');
      const sdoc = parser.parseFromString(xml, 'application/xml');
      const rows = [];
      let maxCol = 0;
      for (const r of sdoc.getElementsByTagNameNS('*', 'row')) {{
        const cells = new Map();
        for (const c of r.getElementsByTagNameNS('*', 'c')) {{
          const ci = colIdx(c.getAttribute('r'));
          if (ci > maxCol) maxCol = ci;
          const t = c.getAttribute('t');
          let val = '', isNum = false;
          if (t === 'inlineStr') {{
            val = Array.from(c.getElementsByTagNameNS('*', 't')).map(x => x.textContent).join('');
          }} else {{
            const vEl = c.getElementsByTagNameNS('*', 'v')[0];
            const fEl = c.getElementsByTagNameNS('*', 'f')[0];
            const raw = vEl ? vEl.textContent : '';
            if (t === 's') val = shared[Number(raw)] ?? '';
            else if (t === 'b') val = raw === '1' ? 'TRUE' : 'FALSE';
            else if (raw !== '') {{ val = raw; isNum = !isNaN(Number(raw)); }}
            else if (fEl) val = '=' + (fEl.textContent || '');
          }}
          cells.set(ci, {{ val, isNum }});
        }}
        rows.push(cells);
      }}
      const tbl = document.createElement('table');
      const thead = document.createElement('thead');
      const htr = document.createElement('tr');
      const corner = document.createElement('th'); corner.className = 'rn'; corner.textContent = '#'; htr.appendChild(corner);
      for (let c = 0; c <= maxCol; c++) {{ const th = document.createElement('th'); th.textContent = colName(c); htr.appendChild(th); }}
      thead.appendChild(htr); tbl.appendChild(thead);
      const tbody = document.createElement('tbody');
      const frag = document.createDocumentFragment();
      rows.forEach((cells, ri) => {{
        const tr = document.createElement('tr');
        const rn = document.createElement('td'); rn.className = 'rn'; rn.textContent = String(ri + 1); tr.appendChild(rn);
        for (let c = 0; c <= maxCol; c++) {{
          const td = document.createElement('td');
          const cell = cells.get(c);
          if (cell) {{ td.textContent = cell.val; if (cell.isNum) td.className = 'num'; }}
          tr.appendChild(td);
        }}
        frag.appendChild(tr);
      }});
      tbody.appendChild(frag);
      tbl.appendChild(tbody);
      wrapEl.innerHTML = '';
      wrapEl.appendChild(tbl);
    }}
    sheets.forEach((sh, i) => {{
      const b = document.createElement('button');
      b.className = 'tab'; b.textContent = sh.name;
      b.onclick = () => showSheet(i);
      tabsEl.appendChild(b);
    }});
    await showSheet(0);
  }} catch (e) {{
    fail('解析工作表失败：' + e.message);
  }}
}})();
</script>"#
    );
    Ok(html_document(INTERACTIVE_CSP, "", &body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_office_format_and_rejects_corrupt_zip() {
        let s1 = OfficeSession::new(PathBuf::from("slides.pptx"));
        assert_eq!(s1.format(), "pptx");
        let s2 = OfficeSession::new(PathBuf::from("report.docx"));
        assert_eq!(s2.format(), "docx");

        let mut s = OfficeSession::new(PathBuf::from("nonexistent.docx"));
        assert!(s.prepare_host_html().is_err());
    }
}
