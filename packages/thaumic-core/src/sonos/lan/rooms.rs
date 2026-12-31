//! Rooms joining and leaving groups over port 1443.
//!
//! `groups:1 modifyGroupMembers` adds players to a group, sent to its
//! coordinator, or takes the room it is sent to out of its own group, which
//! works with the coordinator unplugged (2.2 s, measured on firmware 86.10).
//! Its reply can come before the change, or seconds after it (2.55 s when a
//! coordinator left its group), so a change counts only once a fresh
//! `getGroups` shows it. As on port 1400 a joining room plays
//! what its new group plays with no command of its own, and a coordinator
//! that leaves hands its group, session and all, to the first room left in
//! it (measured on firmware 86.10).

use std::time::Duration;

use serde_json::json;

use super::client::LanClient;
use super::protocol::{code, transport_error, Command, Groups, Target};
use crate::error::SoapResult;

/// The groups namespace.
const GROUPS: &str = "groups:1";

/// The command that adds and removes a group's players.
const MODIFY: &str = "modifyGroupMembers";

/// How long a change may take to show in the groups.
pub const CONFIRM_WITHIN: Duration = Duration::from_secs(5);

impl LanClient {
    /// The groups as they are now, read through `ip`.
    async fn fresh_groups(&self, ip: &str) -> SoapResult<Groups> {
        let household_id = self.household()?;
        self.read_groups(ip, &household_id).await
    }

    /// Waits until the groups read through `ip` show `done`.
    async fn confirm(&self, ip: &str, done: impl Fn(&Groups) -> bool) -> SoapResult<()> {
        let household_id = self.household()?;
        let groups = self
            .hub()
            .wait_for_groups(ip, &household_id, CONFIRM_WITHIN, done)
            .await?;
        self.keep_groups(ip, &groups);
        Ok(())
    }

    /// Puts the room at `ip` in the group `coordinator_uuid` leads.
    ///
    /// A room leading a cast of ours ends it first: on port 1400 the join's
    /// new transport replaces it, and here nothing else would, leaving its
    /// session on the room and the route held.
    pub(super) async fn join(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()> {
        if self.has_cast(ip) {
            self.end_cast(ip).await;
        }
        let groups = self.fresh_groups(ip).await?;
        let player = self.player(ip)?;
        let joined = |g: &Groups| {
            g.group_of(&player)
                .is_some_and(|group| group.coordinator_id == coordinator_uuid)
        };
        // Only the coordinator's address: the room can go on listing it where
        // it was.
        let coordinator_ip = groups
            .ip_of(coordinator_uuid)
            .ok_or_else(|| {
                transport_error(
                    code::BAD_REPLY,
                    format!("{coordinator_uuid} is not in the household"),
                )
            })?
            .to_string();
        // The room can say it is in the group while the coordinator does not
        // have it, and then plays nothing (2026-12-22).
        let listed = joined(&self.fresh_groups(&coordinator_ip).await?);
        if joined(&groups) && listed {
            return Ok(());
        }
        self.on_group(
            &coordinator_ip,
            GROUPS,
            MODIFY,
            json!({ "playerIdsToAdd": [&player], "playerIdsToRemove": [] }),
        )
        .await?;
        // A coordinator that still lists the room from before shows nothing:
        // the room itself knows once it has moved.
        let by = if listed { ip } else { &coordinator_ip };
        self.confirm(by, joined).await
    }

    /// The addresses of the rooms in one group with the room at `ip`.
    pub(super) async fn members_with(&self, ip: &str) -> SoapResult<Vec<String>> {
        let groups = self.fresh_groups(ip).await?;
        let player = self.player(ip)?;
        let members = groups.group_of(&player).map(|group| &group.player_ids);
        Ok(members
            .into_iter()
            .flatten()
            .filter(|id| **id != player)
            .filter_map(|id| groups.ip_of(id))
            .map(str::to_string)
            .collect())
    }

    /// The one of `members` that leads the others now that `left` is out of
    /// their group, as the first of them to answer has it.
    pub(super) async fn leader_of(&self, members: &[String], left: &str) -> Option<String> {
        for ip in members {
            let (Ok(groups), Ok(player)) = (self.fresh_groups(ip).await, self.player(ip)) else {
                continue;
            };
            let leader = groups
                .group_of(&player)
                .and_then(|group| groups.ip_of(&group.coordinator_id))
                .filter(|leader| *leader != left && members.iter().any(|m| m == leader));
            if let Some(leader) = leader {
                return Some(leader.to_string());
            }
        }
        None
    }

    /// Takes the room at `ip` out of its group, so it stands alone. A
    /// coordinator hands its group to the first room left in it.
    ///
    /// The room is asked itself, never its coordinator, so it can leave one
    /// that no longer answers.
    pub(super) async fn leave(&self, ip: &str) -> SoapResult<()> {
        let groups = self.fresh_groups(ip).await?;
        let player = self.player(ip)?;
        let Some(group) = groups.group_of(&player) else {
            return Err(transport_error(
                code::BAD_REPLY,
                format!("{ip} is in no group"),
            ));
        };
        if group.player_ids.len() <= 1 {
            return Ok(());
        }
        let leave = Command::new(GROUPS, MODIFY, Target::Group(group.id.clone()))
            .with_body(json!({ "playerIdsToAdd": [], "playerIdsToRemove": [&player] }));
        self.hub().call(ip, &self.household()?, &leave).await?;
        let alone = |g: &Groups| {
            g.group_of(&player)
                .is_some_and(|group| group.player_ids == [player.clone()])
        };
        self.confirm(ip, alone).await
    }
}
