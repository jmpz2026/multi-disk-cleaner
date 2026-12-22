//! Past scans: totals and large folders only, never files.

use crate::{text, Db};
use rusqlite::{params, OptionalExtension};

/// Paths are private, so deleted ones are also overwritten in the file.
pub(crate) const TABLES: &str = "PRAGMA secure_delete = ON;
    CREATE TABLE IF NOT EXISTS scans(id INTEGER PRIMARY KEY, drive TEXT NOT NULL, at INTEGER NOT NULL,
        fast INTEGER NOT NULL, size INTEGER NOT NULL, free INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS scans_by_drive ON scans(drive, id);
    CREATE TABLE IF NOT EXISTS folders(scan INTEGER NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL,
        PRIMARY KEY(scan, path)) WITHOUT ROWID;";

/// Scans kept for each drive.
const KEEP: i64 = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub id: i64,
    /// Seconds since 1970.
    pub at: i64,
    pub fast: bool,
    pub size: u64,
    pub free: u64,
}

fn past(r: &rusqlite::Row) -> rusqlite::Result<Past> {
    let (size, free): (i64, i64) = (r.get(3)?, r.get(4)?);
    Ok(Past { id: r.get(0)?, at: r.get(1)?, fast: r.get(2)?, size: size as u64, free: free as u64 })
}

impl Db {
    /// Saves everything or nothing, and forgets the oldest scans of the same drive. `scan.id` is ignored.
    pub fn save_scan(&self, drive: &str, scan: &Past, folders: &[(String, u64)]) -> Result<i64, String> {
        let mut c = self.0.lock().unwrap();
        let t = c.transaction().map_err(text)?;
        t.execute(
            "INSERT INTO scans(drive, at, fast, size, free) VALUES(?1, ?2, ?3, ?4, ?5)",
            params![drive, scan.at, scan.fast, scan.size as i64, scan.free as i64],
        )
        .map_err(text)?;
        let id = t.last_insert_rowid();
        {
            // Names that are not valid text can repeat after they are replaced.
            let mut add = t.prepare("INSERT OR IGNORE INTO folders VALUES(?1, ?2, ?3)").map_err(text)?;
            for (path, size) in folders {
                add.execute(params![id, path, *size as i64]).map_err(text)?;
            }
        }
        let old = "SELECT id FROM scans WHERE drive = ?1 ORDER BY id DESC LIMIT -1 OFFSET ?2";
        t.execute(&format!("DELETE FROM folders WHERE scan IN ({old})"), params![drive, KEEP]).map_err(text)?;
        t.execute(&format!("DELETE FROM scans WHERE id IN ({old})"), params![drive, KEEP]).map_err(text)?;
        t.commit().map_err(text)?;
        Ok(id)
    }

    /// The scans of one drive, newest first.
    pub fn scans(&self, drive: &str) -> Result<Vec<Past>, String> {
        let c = self.0.lock().unwrap();
        let mut q =
            c.prepare("SELECT id, at, fast, size, free FROM scans WHERE drive = ?1 ORDER BY id DESC").map_err(text)?;
        let rows = q.query_map([drive], past).map_err(text)?;
        rows.collect::<Result<_, _>>().map_err(text)
    }

    /// `None` if that scan was forgotten or belongs to another drive.
    pub fn folders(&self, drive: &str, scan: i64) -> Result<Option<Vec<(String, u64)>>, String> {
        let c = self.0.lock().unwrap();
        let sql = "SELECT 1 FROM scans WHERE id = ?1 AND drive = ?2";
        if c.query_row(sql, params![scan, drive], |_| Ok(())).optional().map_err(text)?.is_none() {
            return Ok(None);
        }
        let mut q = c.prepare("SELECT path, size FROM folders WHERE scan = ?1").map_err(text)?;
        let rows = q.query_map([scan], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64))).map_err(text)?;
        rows.collect::<Result<Vec<_>, _>>().map(Some).map_err(text)
    }

    /// Forgets the scans of every drive.
    pub fn clear_scans(&self) -> Result<(), String> {
        let mut c = self.0.lock().unwrap();
        let t = c.transaction().map_err(text)?;
        t.execute("DELETE FROM folders", []).map_err(text)?;
        t.execute("DELETE FROM scans", []).map_err(text)?;
        t.commit().map_err(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(at: i64) -> Past {
        Past { id: 0, at, fast: at % 2 == 0, size: 1 << 40, free: 7 }
    }

    #[test]
    fn keeps_the_last_scans_of_each_drive() {
        let dir = std::env::temp_dir().join(format!("mdc-history-{}", std::process::id()));
        let file = dir.join("data.sqlite");
        let db = Db::open(&file).unwrap();
        let first = db.save_scan("C", &scan(1), &[("C:\\secret-name".into(), 5)]).unwrap();
        let other = db.save_scan("D", &scan(2), &[("D:\\b".into(), 6), ("D:\\b".into(), 6)]).unwrap();
        assert_eq!(db.folders("C", first).unwrap(), Some(vec![("C:\\secret-name".into(), 5)]));
        assert_eq!(db.folders("D", first).unwrap(), None);
        for at in 0..KEEP {
            db.save_scan("C", &scan(100 + at), &[("C:\\a".into(), 1)]).unwrap();
        }
        let kept = db.scans("C").unwrap();
        assert_eq!(kept.len(), KEEP as usize);
        assert_eq!(kept[0], Past { id: kept[0].id, ..scan(99 + KEEP) });
        assert_eq!(db.folders("C", first).unwrap(), None);
        assert_eq!(db.scans("D").unwrap().len(), 1);
        assert_eq!(db.folders("D", other).unwrap().unwrap().len(), 1);
        db.set("a", "1").unwrap();
        db.clear_scans().unwrap();
        assert!(db.scans("C").unwrap().is_empty() && db.scans("D").unwrap().is_empty());
        assert_eq!(db.setting("a").unwrap().as_deref(), Some("1"));
        drop(db);
        let bytes = std::fs::read(&file).unwrap();
        assert!(!bytes.windows(11).any(|w| w == b"secret-name"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
