//! Screen time for profiles: how long a day one may watch (another limit on weekends if wanted) and a bedtime
//! from which nothing starts and what plays stops. Set per person under Users & invites, checked when a video
//! starts (its decision and its streams) and with every progress report, whose answer then stops the player.
//! Admins have none. The day and the times are the server's local time (`utc_offset_minutes`).

use crate::data::db::{Db, ScreenTime, User};

/// What screen time says now: refused with a reason, or how many minutes are left (None = no end in sight).
#[derive(Debug, PartialEq)]
pub struct Verdict {
    pub refused: Option<String>,
    pub minutes_left: Option<u64>,
}

/// "20:00" as minutes after midnight.
pub fn minutes_of(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// A time as given ("7:5" → "07:05"), or an error for one that is not a time. Empty stays empty.
pub fn clean_time(t: &str) -> Result<String, String> {
    if t.trim().is_empty() { return Ok(String::new()); }
    let m = minutes_of(t).ok_or_else(|| format!("{} is not a time like 20:00", t.trim()))?;
    Ok(format!("{:02}:{:02}", m / 60, m % 60))
}

/// Whether anything is to be checked for this person.
pub fn applies(db: &Db, user: &User) -> bool {
    db.settings.screen_time && !user.admin && !user.screen.is_empty()
}

/// The local day's start (as a UTC time), the minute of the day, and whether it is a Saturday or Sunday.
fn local_day(now: u64, offset_minutes: i64) -> (u64, u32, bool) {
    let local = now as i64 + offset_minutes * 60;
    let day = local.div_euclid(86400);
    let minute = (local.rem_euclid(86400) / 60) as u32;
    // 1 January 1970 was a Thursday: 0 = Sunday.
    let weekday = (day + 4).rem_euclid(7);
    ((day * 86400 - offset_minutes * 60).max(0) as u64, minute, weekday == 0 || weekday == 6)
}

/// The limit for today in minutes.
fn today_limit(s: &ScreenTime, weekend: bool) -> Option<u32> {
    if weekend { s.weekend_minutes.or(s.minutes) } else { s.minutes }
}

/// How much was watched today (ms): the plays that ended (the statistics' sessions) and `open_ms` of those
/// going on now.
pub fn used_ms(db: &Db, user: u64, now: u64, open_ms: u64) -> u64 {
    let (start, _, _) = local_day(now, db.settings.utc_offset_minutes);
    db.sessions.iter().filter(|s| s.user_id == user && s.at >= start).map(|s| s.watched_ms).sum::<u64>() + open_ms
}

/// What screen time says for `user` at `now`, with `open_ms` watched in plays that are going on.
pub fn check(db: &Db, user: &User, now: u64, open_ms: u64) -> Verdict {
    if !applies(db, user) { return Verdict { refused: None, minutes_left: None }; }
    let s = &user.screen;
    let (_, minute, weekend) = local_day(now, db.settings.utc_offset_minutes);
    let mut left: Option<u64> = None;
    if let (Some(from), Some(until)) = (minutes_of(&s.bedtime), minutes_of(&s.until)) {
        let inside = if from <= until { minute >= from && minute < until } else { minute >= from || minute < until };
        if inside && from != until {
            return Verdict { refused: Some(format!("It is bedtime: watching is possible again from {}.", s.until.trim())), minutes_left: Some(0) };
        }
        left = Some(((from + 1440 - minute) % 1440) as u64);
    }
    if let Some(limit) = today_limit(s, weekend) {
        let used = used_ms(db, user.id, now, open_ms);
        let rest = (limit as u64 * 60_000).saturating_sub(used) / 60_000;
        if used >= limit as u64 * 60_000 {
            return Verdict { refused: Some("Today's screen time is used up. See you tomorrow!".into()), minutes_left: Some(0) };
        }
        left = Some(left.map_or(rest, |l| l.min(rest)));
    }
    Verdict { refused: None, minutes_left: left }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::db::PlaySession;
    use serde_json::json;

    fn db_with(offset: i64) -> (Db, User) {
        let mut db: Db = serde_json::from_value(json!({"version": 1, "machine_id": "x", "next_id": 9, "settings": crate::data::db::Settings::default(),
            "sections": [], "items": {}, "users": [], "invites": [], "tokens": [], "playlists": [], "views": {}, "plugins": {}})).unwrap();
        db.settings.utc_offset_minutes = offset;
        let user: User = serde_json::from_value(json!({"id": 2, "username": "kid", "password_hash": "x", "salt": "x", "admin": false, "created_at": 0})).unwrap();
        (db, user)
    }
    // Wednesday 2026-12-16 12:00 UTC, and the Saturday after.
    const WED_NOON: u64 = 1_797_422_400;
    const SAT_NOON: u64 = WED_NOON + 3 * 86400;

    #[test]
    fn times_are_read_and_written_as_hours_and_minutes() {
        assert_eq!(minutes_of("20:00"), Some(1200));
        assert_eq!(minutes_of("7:05"), Some(425));
        assert_eq!(minutes_of("24:00"), None);
        assert_eq!(clean_time(" 7:5 "), Ok("07:05".into()));
        assert_eq!(clean_time(""), Ok(String::new()));
        assert!(clean_time("abends").is_err());
    }

    #[test]
    fn nothing_for_an_admin_without_settings_or_with_the_switch_off() {
        let (mut db, mut user) = db_with(0);
        assert_eq!(check(&db, &user, WED_NOON, 0), Verdict { refused: None, minutes_left: None });
        user.screen.minutes = Some(0);
        assert!(check(&db, &user, WED_NOON, 0).refused.is_some());
        db.settings.screen_time = false;
        assert!(check(&db, &user, WED_NOON, 0).refused.is_none());
        db.settings.screen_time = true;
        user.admin = true;
        assert!(check(&db, &user, WED_NOON, 0).refused.is_none());
    }

    #[test]
    fn a_daily_limit_counts_todays_plays_and_the_one_going_on_with_another_on_weekends() {
        let (mut db, mut user) = db_with(60);
        user.screen.minutes = Some(60);
        user.screen.weekend_minutes = Some(120);
        // Yesterday's play does not count; this morning's (local time) does.
        db.sessions.push(PlaySession { user_id: 2, item_id: 1, at: WED_NOON - 86400, watched_ms: 50 * 60_000 });
        db.sessions.push(PlaySession { user_id: 2, item_id: 1, at: WED_NOON - 3 * 3600, watched_ms: 40 * 60_000 });
        db.sessions.push(PlaySession { user_id: 3, item_id: 1, at: WED_NOON - 3600, watched_ms: 40 * 60_000 });
        assert_eq!(check(&db, &user, WED_NOON, 5 * 60_000), Verdict { refused: None, minutes_left: Some(15) });
        let v = check(&db, &user, WED_NOON, 20 * 60_000);
        assert_eq!(v.refused.as_deref(), Some("Today's screen time is used up. See you tomorrow!"));
        // On Saturday two hours.
        db.sessions.push(PlaySession { user_id: 2, item_id: 1, at: SAT_NOON - 3600, watched_ms: 90 * 60_000 });
        assert_eq!(check(&db, &user, SAT_NOON, 0).minutes_left, Some(30));
    }

    #[test]
    fn bedtime_over_midnight_in_local_time_and_the_minutes_until_it() {
        // UTC+1: noon UTC is 13:00 local.
        let (db, mut user) = db_with(60);
        user.screen.bedtime = "20:00".into();
        user.screen.until = "07:00".into();
        assert_eq!(check(&db, &user, WED_NOON, 0), Verdict { refused: None, minutes_left: Some(7 * 60) });
        let late = check(&db, &user, WED_NOON + 8 * 3600, 0);
        assert_eq!(late.refused.as_deref(), Some("It is bedtime: watching is possible again from 07:00."));
        assert!(check(&db, &user, WED_NOON + 17 * 3600, 0).refused.is_some(), "06:00 the next morning");
        assert!(check(&db, &user, WED_NOON + 18 * 3600, 0).refused.is_none(), "07:00");
        // A limit that ends sooner wins.
        user.screen.minutes = Some(30);
        assert_eq!(check(&db, &user, WED_NOON, 0).minutes_left, Some(30));
    }
}
