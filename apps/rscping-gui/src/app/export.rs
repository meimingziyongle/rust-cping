//! 主页扫描结果导出（CSV / JSON）。

use super::{App, Status};
use crate::HOSTS;
use crate::util::now_millis;
use eframe::egui;
use rscping_core::ProbeOutcome;
use std::path::PathBuf;

impl App {
    /// 导出目录：优先 `下载`，否则当前目录；文件名带网段与毫秒时间戳。
    fn export_path(&self, ext: &str) -> Option<PathBuf> {
        let dir = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|p| p.join("Downloads"))
            .filter(|p| p.is_dir())
            .or_else(|| std::env::current_dir().ok())?;
        Some(dir.join(format!("rscping-{}-{}.{}", self.base_string(), now_millis(), ext)))
    }

    pub(crate) fn export_home(&mut self, ctx: &egui::Context, json: bool) {
        let rules = self.rules();
        let base = self.base_string();
        let mut csv = String::from("ip,status,tier,rtt_ms\n");
        let mut json_body = String::from("[\n");
        let mut rows = 0usize;

        for idx in 0..HOSTS {
            let ip = format!("{base}.{idx}");
            let kind = self.kind_of(idx, rules);
            let outcome = self.cells[idx].outcome.as_ref();
            let (status, rtt) = match outcome {
                Some(ProbeOutcome::Alive { rtt }) => ("alive", Some(rtt.as_millis() as u64)),
                Some(_) => ("timeout", None),
                None => match self.cells[idx].status {
                    Status::Disabled => ("disabled", None),
                    Status::Scanning => ("scanning", None),
                    _ => ("idle", None),
                },
            };
            let tier = kind.as_str();
            let rtt_csv = rtt.map(|v| v.to_string()).unwrap_or_default();
            let rtt_json = rtt.map(|v| v.to_string()).unwrap_or_else(|| "null".into());
            csv.push_str(&format!("{ip},{status},{tier},{rtt_csv}\n"));
            json_body.push_str(&format!(
                "  {{\"ip\":\"{ip}\",\"status\":\"{status}\",\"tier\":\"{tier}\",\"rtt_ms\":{rtt_json}}}{}\n",
                if idx + 1 == HOSTS { "" } else { "," }
            ));
            if outcome.is_some() {
                rows += 1;
            }
        }
        json_body.push_str("]\n");

        let ext = if json { "json" } else { "csv" };
        let label = if json { "JSON" } else { "CSV" };
        let Some(path) = self.export_path(ext) else {
            self.set_notice(format!("导出 {label} 失败：找不到可写目录"));
            return;
        };
        let content = if json { json_body } else { csv };
        match std::fs::write(&path, content) {
            Ok(()) => {
                let path_text = path.display().to_string();
                ctx.copy_text(path_text.clone());
                self.set_notice(format!("已导出 {label}（{rows} 条），路径已复制\n{path_text}"));
            }
            Err(e) => self.set_notice(format!("导出 {label} 失败：{e}")),
        }
    }
}
