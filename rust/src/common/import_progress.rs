// Track acknowledged writes only. A transport failure cannot establish whether a write landed.
#[derive(Default)]
pub(crate) struct ImportProgress {
    total: usize,
    position: usize,
    current: String,
    completed: Vec<String>,
}

impl ImportProgress {
    pub(crate) fn new(total: usize) -> Self {
        Self {
            total,
            ..Self::default()
        }
    }

    pub(crate) fn start(&mut self, index: usize, id: &str) {
        self.position = index + 1;
        self.current = if id.is_empty() {
            format!("item {}", self.position)
        } else {
            id.to_owned()
        };
    }

    pub(crate) fn acknowledge(&mut self) {
        self.completed.push(self.current.clone());
    }

    fn summary(&self, domain: &str) -> Option<String> {
        if self.position == 0 {
            return None;
        }
        Some(format!(
            "{domain} import stopped at {}/{} {:?}. Acknowledged writes ({}): {:?}. Later items not attempted: {}. Check the target before retrying or restoring.",
            self.position, self.total, self.current, self.completed.len(), self.completed, self.total-self.position
        ))
    }

    pub(crate) fn report(&self, domain: &str) -> bool {
        if let Some(summary) = self.summary(domain) {
            eprintln!("{summary}");
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_write_failure_still_offers_recovery() {
        let mut progress = ImportProgress::new(1);
        assert!(!progress.report("Dashboard"));
        progress.start(0, "single");
        assert!(progress.report("Dashboard"));
        let summary = progress.summary("Dashboard").unwrap();
        assert!(summary.contains("1/1") && summary.contains("Acknowledged writes (0)"));
    }

    #[test]
    fn partial_import_separates_skips_acknowledgements_and_uncertain_item() {
        let mut progress = ImportProgress::new(4);
        assert!(progress.summary("Dashboard").is_none());
        progress.start(0, "skipped");
        progress.start(1, "batch-a");
        progress.acknowledge();
        progress.start(2, "batch-b\n");
        let summary = progress.summary("Dashboard").unwrap();
        assert!(summary.contains(r#"3/4 "batch-b\n""#));
        assert!(summary.contains(r#"Acknowledged writes (1): ["batch-a"]"#));
        assert!(summary.contains("not attempted: 1"));
        assert!(!summary.contains("skipped"));
        assert!(!summary.contains('\n'));
    }

    #[test]
    fn receipt_failure_reports_the_acknowledged_current_item() {
        let mut progress = ImportProgress::new(2);
        progress.start(0, "created");
        progress.acknowledge();
        let summary = progress.summary("Alert").unwrap();
        assert!(summary.contains(r#"1/2 "created""#));
        assert!(summary.contains(r#"Acknowledged writes (1): ["created"]"#));
        assert!(summary.contains("not attempted: 1"));
    }
}
