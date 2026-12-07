//! 등록된 리스트 저장소 (JSON 파일) 및 업데이트 시 변경 내역 계산

use crate::api::{TrackInfo, split_status};
use crate::excel::{Item, RowResult, SourceFormat};
use crate::tracker::Category;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub item: Item,
    /// 마지막으로 성공한 조회 결과
    #[serde(default)]
    pub info: Option<TrackInfo>,
    /// 마지막 조회가 실패한 경우 오류 메시지
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub checked_at: Option<String>,
}

/// 최종 처리 단계 요약
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LastStep {
    pub state: String,
    pub detail: String,
    pub datetime: String,
    pub location: String,
}

impl Entry {
    pub fn category(&self) -> Category {
        match (&self.info, &self.error) {
            (_, Some(_)) => Category::Error,
            (Some(i), None) => Category::of(i),
            (None, None) => Category::NotQueried,
        }
    }

    pub fn last_step(&self) -> Option<LastStep> {
        let info = self.info.as_ref()?;
        Some(match info.last_event() {
            Some(e) => {
                let (state, detail) = split_status(&e.status);
                LastStep {
                    state,
                    detail,
                    datetime: format!("{} {}", e.date, e.time).trim().to_string(),
                    location: e.location.clone(),
                }
            }
            None => {
                let (state, detail) = split_status(&info.track_state);
                LastStep { state, detail, ..Default::default() }
            }
        })
    }
}

/// 업데이트로 변경된 1건
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    pub seq: String,
    pub regi_no: String,
    pub receiver: String,
    pub before: LastStep,
    pub after: LastStep,
}

/// 마지막 업데이트 기록
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateLog {
    pub at: String,
    pub changes: Vec<Change>,
    /// 이번에 처음 조회된 건수
    pub first_checked: usize,
    /// 이번 업데이트에서 실패한 건수
    pub failed: usize,
    /// 업데이트 직전 분류별 건수
    pub before_counts: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackList {
    pub id: u64,
    pub name: String,
    pub source: String,
    pub format: SourceFormat,
    pub created_at: String,
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub last_update: Option<UpdateLog>,
}

impl TrackList {
    pub fn counts(&self) -> BTreeMap<Category, usize> {
        let mut m: BTreeMap<Category, usize> = Category::ALL.iter().map(|c| (*c, 0)).collect();
        for e in &self.entries {
            *m.entry(e.category()).or_default() += 1;
        }
        m
    }

    /// 조회 결과를 반영하고 변경 내역을 기록한다.
    pub fn apply_results(&mut self, results: Vec<Result<TrackInfo, String>>, now: &str) {
        let before_counts = self.counts().into_iter().map(|(c, n)| (c.label().to_string(), n)).collect();
        let mut log = UpdateLog { at: now.to_string(), before_counts, ..Default::default() };

        for (e, r) in self.entries.iter_mut().zip(results) {
            let before = e.last_step();
            match r {
                Ok(info) => {
                    e.info = Some(info);
                    e.error = None;
                }
                Err(msg) => {
                    // 실패 시 이전 결과는 유지
                    e.error = Some(msg);
                    log.failed += 1;
                }
            }
            e.checked_at = Some(now.to_string());
            let after = e.last_step();
            match (before, after) {
                (Some(b), Some(a)) if b != a => log.changes.push(Change {
                    seq: e.item.seq.clone(),
                    regi_no: e.item.regi_no.clone(),
                    receiver: e.item.receiver.clone(),
                    before: b,
                    after: a,
                }),
                (None, Some(_)) => log.first_checked += 1,
                _ => {}
            }
        }
        self.last_update = Some(log);
    }

    pub fn export_rows(&self) -> Vec<RowResult> {
        self.entries
            .iter()
            .map(|e| {
                let r = match (&e.info, &e.error) {
                    (Some(i), _) => Ok(i.clone()),
                    (None, Some(err)) => Err(err.clone()),
                    (None, None) => Err("미조회".into()),
                };
                (e.item.clone(), r)
            })
            .collect()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub lists: Vec<TrackList>,
    #[serde(default)]
    pub next_id: u64,
    /// 화면에서 입력한 서비스키 (.env 보다 우선)
    #[serde(default)]
    pub service_key: Option<String>,
}

impl Store {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("post-tracker").join("lists.json")
    }

    pub fn load(path: &Path) -> Result<Store> {
        if !path.exists() {
            return Ok(Store::default());
        }
        let s = std::fs::read_to_string(path).with_context(|| format!("읽기 실패: {}", path.display()))?;
        serde_json::from_str(&s).with_context(|| format!("데이터 파일 손상: {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path).with_context(|| format!("저장 실패: {}", path.display()))?;
        Ok(())
    }

    pub fn add_list(&mut self, name: String, source: String, format: SourceFormat, items: Vec<Item>, now: &str) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        // 같은 이름이 있으면 (2), (3)… 붙이기
        let mut unique = name.clone();
        let mut n = 2;
        while self.lists.iter().any(|l| l.name == unique) {
            unique = format!("{name} ({n})");
            n += 1;
        }
        self.lists.push(TrackList {
            id,
            name: unique,
            source,
            format,
            created_at: now.to_string(),
            entries: items
                .into_iter()
                .map(|item| Entry { item, info: None, error: None, checked_at: None })
                .collect(),
            last_update: None,
        });
        id
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut TrackList> {
        self.lists.iter_mut().find(|l| l.id == id)
    }

    pub fn get(&self, id: u64) -> Option<&TrackList> {
        self.lists.iter().find(|l| l.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::TrackEvent;

    fn info(status: &str, time: &str) -> TrackInfo {
        TrackInfo {
            track_state: status.into(),
            events: vec![TrackEvent { sort_no: 0, date: "2026-12-01".into(), time: time.into(), status: status.into(), location: "남울산".into(), remark: String::new() }],
            ..Default::default()
        }
    }

    #[test]
    fn change_detection() {
        let mut s = Store::default();
        let items = (0..3)
            .map(|i| Item { seq: i.to_string(), regi_no: format!("123456789012{i}"), ..Default::default() })
            .collect();
        let id = s.add_list("t".into(), "x".into(), SourceFormat::Basic, items, "now");
        let l = s.get_mut(id).unwrap();

        l.apply_results(vec![Ok(info("배달준비", "08:00")), Ok(info("배달준비", "08:00")), Err("e".into())], "t1");
        let log = l.last_update.as_ref().unwrap();
        assert_eq!((log.changes.len(), log.first_checked, log.failed), (0, 2, 1));

        l.apply_results(
            vec![Ok(info("배달완료 (배달) (수령인:김**님 - 본인)", "14:00")), Ok(info("배달준비", "08:00")), Err("e".into())],
            "t2",
        );
        let log = l.last_update.as_ref().unwrap();
        assert_eq!(log.changes.len(), 1);
        assert_eq!(log.changes[0].after.state, "배달완료");
        assert_eq!(log.changes[0].after.detail, "(배달) (수령인:김**님 - 본인)");
        let c = l.counts();
        assert_eq!((c[&Category::Delivered], c[&Category::InProgress], c[&Category::Error]), (1, 1, 1));
    }
}
