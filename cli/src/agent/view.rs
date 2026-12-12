//! the snapshot, built from what the agent already keeps: its state, its board, the
//! retained record and the token cache; it reads nothing from Docker or GitHub and
//! never holds a token or a JIT configuration.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::host_config::{FileStatus, Loaded, Migration, MigrationFailure, Origin};
use crate::image::check::{Freshness, freshness_findings, status_fields};
use crate::image::macos_base::MACOS_BASE;
use crate::image::macos_golden::{self, MacosFreshness};
use crate::profile::{Os, Profile};
use crate::runtime::backend::{ExportOutcome, HostWait};
use crate::runtime::board::{Board, PoolState, Row, SlotState};
use crate::runtime::diagnostic::BUNDLE_QUOTA;
use crate::runtime::retained::Retained;
use crate::token_store::TokenKey;
use crate::validate::{Entry, PoolTarget};

use super::config::Change;
use super::core::LEAVING;
use super::on_demand::{ListenerState, View as ListenerView};
use super::snapshot::{
    AgentInfo, ConfigurationInfo, DiagnosticContainer, DiagnosticFinding, DiagnosticsInfo,
    ImageInfo, ImageLine, ImageWarning, InUseInfo, Leftover, MigrationInfo, OnDemandInfo,
    OrganizationInfo, PendingRegistration, PoolInfo, RepositoryInfo, RunnerInfo, Snapshot,
    UpdateInfo,
};
use super::state::{Inner, Phase};
use super::tokens::StoreTokens;

/// why a pool an apply restarts is preparing.
pub const RESTARTING: &str = "the edit of the configuration restarts it";

type RowsByName<'a, T> = BTreeMap<&'a str, &'a Row<T>>;

fn by_name<T>(rows: &[Row<T>]) -> RowsByName<'_, T> {
    rows.iter().map(|row| (row.name.as_str(), row)).collect()
}

/// everything a snapshot is read from.
pub struct View<'a> {
    pub version: &'a str,
    pub inner: &'a Inner,
    pub config_path: &'a str,
    pub board: &'a Board,
    pub retained: &'a Retained,
    pub tokens: &'a StoreTokens,
    pub listeners: &'a BTreeMap<String, ListenerView>,
    /// the containers a stop could not remove.
    pub left: &'a [String],
    pub now: SystemTime,
}

#[must_use]
pub fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn export_word(outcome: ExportOutcome) -> &'static str {
    match outcome {
        ExportOutcome::Complete => "complete",
        ExportOutcome::Gap => "gap",
        ExportOutcome::SinkFull => "sink_full",
        ExportOutcome::Failed => "failed",
        ExportOutcome::Skipped => "skipped",
        ExportOutcome::AlreadyExported => "already_exported",
    }
}

fn warning(finding: &Freshness) -> ImageWarning {
    match finding {
        Freshness::NotBuiltByMarshal => ImageWarning {
            code: "not_built_by_marshal".to_string(),
            ..ImageWarning::default()
        },
        Freshness::PackagesOld { days } => ImageWarning {
            code: "packages_old".to_string(),
            days: Some(*days),
            version: None,
        },
        Freshness::ImageOld { days } => ImageWarning {
            code: "image_old".to_string(),
            days: Some(*days),
            version: None,
        },
        Freshness::RunnerOld { version, days } => ImageWarning {
            code: "runner_old".to_string(),
            days: Some(*days),
            version: Some(version.clone()),
        },
        Freshness::RunnerMayBeNewer { version, days } => ImageWarning {
            code: "runner_may_be_newer".to_string(),
            days: Some(*days),
            version: Some(version.clone()),
        },
    }
}

/// the configuration part of the snapshot: the path, the problems, and what the
/// latest load found.
fn configuration(path: &str, inner: &Inner) -> ConfigurationInfo {
    let mut info = ConfigurationInfo {
        path: path.to_string(),
        problems: inner.problems().to_vec(),
        ..ConfigurationInfo::default()
    };
    let Some(loaded) = &inner.loaded else {
        return info;
    };
    info.status = file_status_word(loaded.file).to_string();
    info.in_use = loaded.in_use.as_ref().map(|in_use| InUseInfo {
        source: match in_use.origin {
            Origin::File => "file",
            Origin::LastValid => "last_valid",
            Origin::Json => "json",
        }
        .to_string(),
        read_at: millis(in_use.read_at),
    });
    info.migration = migration(loaded);
    info.last_apply.clone_from(&inner.last_apply);
    info
}

fn file_status_word(status: FileStatus) -> &'static str {
    match status {
        FileStatus::Valid => "valid",
        FileStatus::Invalid => "invalid",
        FileStatus::Missing => "missing",
        FileStatus::Unreadable => "unreadable",
    }
}

fn migration(loaded: &Loaded) -> Option<MigrationInfo> {
    let (state, at, reason) = match &loaded.migration {
        Migration::None => return None,
        Migration::Migrated { at } => ("migrated", Some(millis(*at)), None),
        Migration::Pending => ("pending", None, None),
        Migration::Failed(failure) => ("failed", None, Some(migration_failure_text(failure))),
    };
    Some(MigrationInfo {
        state: state.to_string(),
        at,
        reason,
    })
}

/// why a migration failed, in the words the window shows.
#[must_use]
pub fn migration_failure_text(failure: &MigrationFailure) -> String {
    match failure {
        MigrationFailure::JsonRejected(_) => {
            "config.json is not valid, so it was not migrated".to_string()
        }
        MigrationFailure::CheckFailed(why) => {
            format!("config.toml was not written: the converted file failed its check: {why}")
        }
        MigrationFailure::WriteFailed(why) => format!("config.toml was not written: {why}"),
    }
}

impl View<'_> {
    /// the snapshot, not yet fitted to the message limit.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let inner = self.inner;
        let reason = match &inner.phase {
            Phase::Stopped(reason) => Some(reason.wire()),
            _ => None,
        };
        let mut snapshot = Snapshot {
            agent: AgentInfo {
                version: self.version.to_string(),
                state: inner.phase.name().to_string(),
                reason,
                since: millis(inner.since),
                build: inner.build.clone(),
                restart_due: inner.restart_due.map(millis),
                update: inner.drain.as_ref().map(|drain| UpdateInfo {
                    version: drain.version.clone(),
                    waiting: drain.waiting,
                    deadline: millis(drain.deadline),
                    pid: std::process::id(),
                }),
            },
            configuration: configuration(self.config_path, inner),
            leftovers: self
                .left
                .iter()
                .map(|name| Leftover {
                    kind: "container".to_string(),
                    name: name.clone(),
                })
                .chain(self.board.vm_leftovers().into_iter().map(|name| Leftover {
                    kind: "vm_unconfigured_pool".to_string(),
                    name,
                }))
                .collect(),
            images: self.image().into_iter().chain(self.macos_image()).collect(),
            ..Snapshot::default()
        };
        if let Some(plan) = inner.plan() {
            self.token_rows(&plan.entries, &mut snapshot);
            if inner.restart_due.is_none() {
                let pool_rows = self.board.pool_rows();
                let slot_rows = self.board.slot_rows();
                let (pools, slots) = (by_name(&pool_rows), by_name(&slot_rows));
                snapshot.pools = plan
                    .entries
                    .iter()
                    .map(|entry| self.pool(entry, &pools, &slots))
                    .collect();
                // a pool an apply removes is listed until its slots have stopped, the
                // apply's end included; one the file names again is listed as that
                let removed = inner
                    .leaving
                    .iter()
                    .filter(|entry| !plan.entries.iter().any(|named| named.name == entry.name));
                for entry in removed {
                    let mut pool = self.pool(entry, &pools, &slots);
                    pool.runners
                        .retain(|runner| runner.reason.as_deref() == Some(LEAVING));
                    if !pool.runners.is_empty()
                        || pool
                            .on_demand
                            .as_ref()
                            .is_some_and(|info| info.cleanup_incomplete)
                    {
                        pool.state = "stopped".to_string();
                        pool.reason = Some(LEAVING.to_string());
                        pool.slots = 0;
                        snapshot.pools.push(pool);
                    }
                }
            }
        }
        for listener in self
            .listeners
            .values()
            .filter(|view| view.has_pending_cleanup())
        {
            if snapshot
                .pools
                .iter()
                .any(|pool| pool.name == listener.logical_name)
            {
                continue;
            }
            let key = TokenKey::for_pool(&listener.target());
            snapshot.pools.push(PoolInfo {
                name: listener.logical_name.clone(),
                repository: key.to_string(),
                state: "stopped".to_string(),
                reason: Some(LEAVING.to_string()),
                has_token: self.tokens.has_token(&key),
                on_demand: self.on_demand(&listener.logical_name, None, &key),
                ..PoolInfo::default()
            });
        }
        snapshot.runners_up = snapshot.pools.iter().map(|pool| pool.runners_up).sum();
        snapshot.runners_wanted = snapshot.pools.iter().map(|pool| pool.slots).sum();
        snapshot
    }

    /// joins credential rows across pools without merging an organisation key with
    /// a repository key, even when both begin with the same login.
    fn token_rows(&self, entries: &[Entry], snapshot: &mut Snapshot) {
        let mut repositories: BTreeMap<TokenKey, Vec<String>> = BTreeMap::new();
        let mut organizations: BTreeMap<TokenKey, Vec<String>> = BTreeMap::new();
        for entry in entries {
            let by_key = match entry.target {
                PoolTarget::Repository { .. } => &mut repositories,
                PoolTarget::Organization { .. } => &mut organizations,
            };
            by_key
                .entry(TokenKey::for_pool(&entry.target))
                .or_default()
                .push(entry.name.clone());
        }
        for (key, pools) in repositories {
            snapshot.repositories.push(RepositoryInfo {
                has_token: self.tokens.has_token(&key),
                repository: key.to_string(),
                pools,
            });
        }
        for (key, pools) in organizations {
            snapshot.organizations.push(OrganizationInfo {
                has_token: self.tokens.has_token(&key),
                organization: key.to_string(),
                pools,
            });
        }
    }

    /// exposes local lifecycle state, not proof of GitHub registration or group policy.
    fn pool(
        &self,
        entry: &Entry,
        pools: &RowsByName<'_, PoolState>,
        slots: &RowsByName<'_, SlotState>,
    ) -> PoolInfo {
        let listener_key = self
            .listeners
            .get(&entry.name)
            .map(|listener| TokenKey::for_pool(&listener.target()));
        // a repository pool edited to another repository shows the one its cleanup
        // still serves; a listener's target is always a repository, so an
        // organisation entry never takes its key.
        let key = match (&entry.target, &listener_key) {
            (PoolTarget::Repository { .. }, Some(key)) => key.clone(),
            _ => TokenKey::for_pool(&entry.target),
        };
        let restarting = self.inner.applying.as_ref().is_some_and(|applying| {
            applying
                .effects
                .iter()
                .any(|effect| effect.pool == entry.name && effect.change == Change::Restarted)
        });
        let (state, reason) = match pools.get(entry.name.as_str()).map(|row| &row.state) {
            Some(PoolState::WaitingForEngine(_)) => ("waiting_for_docker", None),
            Some(PoolState::Preparing | PoolState::Running) if restarting => {
                ("preparing", Some(RESTARTING.to_string()))
            }
            Some(PoolState::Preparing) => ("preparing", None),
            Some(PoolState::Running) => ("running", None),
            Some(PoolState::Skipped(reason)) => ("skipped", Some(reason.clone())),
            None => ("stopped", self.inner.skips.get(&entry.name).cloned()),
        };
        // a slot an apply stops is listed until its stop sequence ends, whichever of
        // the slots above the pool's count are still on the board
        let prefix = format!("{} slot ", entry.name);
        let mut above: Vec<u32> = slots
            .keys()
            .filter_map(|label| label.strip_prefix(prefix.as_str())?.parse().ok())
            .filter(|number| *number > entry.slots)
            .collect();
        above.sort_unstable();
        let runners: Vec<RunnerInfo> = (1..=entry.slots)
            .chain(above)
            .map(|number| {
                let label = format!("{} slot {number}", entry.name);
                match slots.get(label.as_str()) {
                    Some(row) => {
                        let (state, workload, reason) = match &row.state {
                            SlotState::Registering => ("registering", None, None),
                            SlotState::BackingOff(why) => ("backing_off", None, Some(why.clone())),
                            SlotState::Held(why) => ("held", None, Some(why.clone())),
                            SlotState::Waiting(HostWait::VmLimit) => {
                                ("waiting_for_vm_limit", None, Some(row.state.to_string()))
                            }
                            SlotState::Waiting(HostWait::VmDeletion(vm)) => (
                                "waiting_for_vm_deletion",
                                Some(vm.clone()),
                                Some(row.state.to_string()),
                            ),
                            SlotState::Running(name) => ("running", Some(name.clone()), None),
                            SlotState::RunningVm { vm, .. } => ("running", Some(vm.clone()), None),
                            SlotState::Drained => {
                                ("stopped", None, Some("stopped for an update".to_string()))
                            }
                            SlotState::Leaving(why) => ("stopped", None, Some(why.clone())),
                        };
                        RunnerInfo {
                            slot: number,
                            state: state.to_string(),
                            workload_kind: matches!(
                                row.state,
                                SlotState::RunningVm { .. }
                                    | SlotState::Waiting(HostWait::VmDeletion(_))
                            )
                            .then(|| "vm".to_string()),
                            workload,
                            registered_name: row.state.registered_name().map(str::to_string),
                            reason,
                            since: millis(row.since),
                        }
                    }
                    None => RunnerInfo {
                        slot: number,
                        state: "stopped".to_string(),
                        workload: None,
                        workload_kind: None,
                        registered_name: None,
                        reason: None,
                        since: millis(self.inner.since),
                    },
                }
            })
            .collect();
        let (repository, organization, runner_group) = match &entry.target {
            PoolTarget::Repository { .. } => (key.to_string(), None, None),
            PoolTarget::Organization { runner_group, .. } => (
                String::new(),
                Some(key.to_string()),
                Some(runner_group.clone()),
            ),
        };
        PoolInfo {
            name: entry.name.clone(),
            repository,
            organization,
            runner_group,
            state: state.to_string(),
            reason,
            has_token: self.tokens.has_token(&key),
            runners_up: count(
                runners
                    .iter()
                    .filter(|runner| runner.state == "running")
                    .count(),
            ),
            slots: entry.slots,
            runners,
            // an on-demand pool registers under its scale set's name alone
            labels: entry.scale_set.is_none().then(|| entry.labels.clone()),
            diagnostics: self.diagnostics(entry),
            on_demand: self.on_demand(
                &entry.name,
                entry.scale_set.as_ref(),
                listener_key.as_ref().unwrap_or(&key),
            ),
        }
    }

    /// the live listener remains authoritative while an edit waits for its cleanup.
    fn on_demand(
        &self,
        pool: &str,
        scale_set: Option<&String>,
        key: &TokenKey,
    ) -> Option<OnDemandInfo> {
        let listener = self.listeners.get(pool);
        let name = listener.map(|listener| &listener.scale_set).or(scale_set)?;
        let error = self.tokens.error(key);
        let mut info = OnDemandInfo {
            name: name.clone(),
            state: if error.is_some() {
                "store_error"
            } else {
                "stopped"
            }
            .to_string(),
            store_error_kind: error.as_ref().map(|error| error.kind().word().to_string()),
            store_error_code: error.as_ref().and_then(|error| error.code()),
            ..OnDemandInfo::default()
        };
        if let Some(listener) = listener {
            info.state = match listener.state {
                ListenerState::Listening => "listening",
                ListenerState::AnotherListener => "another_listener",
                ListenerState::Rejected => "rejected",
                ListenerState::StoreError => "store_error",
                ListenerState::BackingOff => "backing_off",
                ListenerState::Stopped => "stopped",
            }
            .to_string();
            info.status = listener.status;
            info.refused_host.clone_from(&listener.refused_host);
            info.reason.clone_from(&listener.reason);
            info.cleanup_incomplete = listener.has_pending_cleanup();
            info.registrations = listener
                .incomplete_registrations
                .iter()
                .map(|pending| PendingRegistration {
                    slot: pending.slot,
                    runner_id: pending.runner_id,
                    name: pending.name.clone(),
                })
                .collect();
        }
        Some(info)
    }

    fn diagnostics(&self, entry: &Entry) -> Option<DiagnosticsInfo> {
        let manual: Vec<String> = self
            .retained
            .unmanaged()
            .into_iter()
            .filter(|(pool, _)| *pool == entry.name)
            .map(|(_, name)| name)
            .collect();
        if !entry.diagnostics && manual.is_empty() {
            return None;
        }
        let ledger = self.retained.ledger(&entry.name);
        Some(DiagnosticsInfo {
            limit: BUNDLE_QUOTA,
            written: ledger.written,
            in_sink: ledger.bundles,
            containers: self
                .retained
                .views()
                .into_iter()
                .filter(|view| view.pool == entry.name)
                .map(|view| DiagnosticContainer {
                    state: if view.finalising {
                        "finalising"
                    } else if view.running {
                        "running"
                    } else {
                        "retained"
                    }
                    .to_string(),
                    bundle: view.bundle_admitted,
                    name: view.name,
                })
                .collect(),
            findings: self
                .retained
                .findings()
                .into_iter()
                .filter(|(_, finding)| finding.pool == entry.name)
                .map(|(container, finding)| DiagnosticFinding {
                    container,
                    export: export_word(finding.export).to_string(),
                    removed: finding.removed,
                    kept: finding.kept,
                })
                .collect(),
            manual_recovery: manual,
        })
    }

    /// the golden macOS VM's entry, after the Linux one, once a check found it or
    /// found none, or, once the image check has run on a host with no macOS pool,
    /// the entry that says it is not used.
    fn macos_image(&self) -> Option<ImageInfo> {
        let Some(golden) = self.inner.macos_golden.as_ref() else {
            return self.macos_not_used().then(|| ImageInfo {
                name: macos_golden::IMAGE_NAME.to_string(),
                lines: vec![ImageLine {
                    name: "golden-vm-version".to_string(),
                    value: "not used, no macOS pool".to_string(),
                }],
                warnings: Vec::new(),
            });
        };
        let golden = golden.as_deref();
        let lines = macos_golden::lines(golden, &MACOS_BASE, self.now)
            .into_iter()
            .map(|(name, value)| ImageLine {
                name: name.to_string(),
                value,
            })
            .collect();
        let warnings = macos_golden::findings(golden, &MACOS_BASE, self.now)
            .into_iter()
            .map(|finding| match finding {
                MacosFreshness::ImageOld { days } => ImageWarning {
                    code: "image_old".to_string(),
                    days: Some(days),
                    version: None,
                },
                MacosFreshness::RunnerMayBeNewer { version, days } => ImageWarning {
                    code: "runner_may_be_newer".to_string(),
                    days: Some(days),
                    version: Some(version),
                },
                MacosFreshness::RunnerOld { version, days } => ImageWarning {
                    code: "runner_old".to_string(),
                    days: Some(days),
                    version: Some(version),
                },
                MacosFreshness::RunnerAgeUnknown => ImageWarning {
                    code: "runner_age_unknown".to_string(),
                    ..ImageWarning::default()
                },
                MacosFreshness::BaseOld { days } => ImageWarning {
                    code: "base_old".to_string(),
                    days: Some(days),
                    version: None,
                },
            })
            .collect();
        Some(ImageInfo {
            name: macos_golden::IMAGE_NAME.to_string(),
            lines,
            warnings,
        })
    }

    /// whether the host runs its pools on Tart with none of them macOS, and its image
    /// check has run, so the golden macOS VM is not used.
    fn macos_not_used(&self) -> bool {
        let checked = matches!(&self.inner.image, Some((_, Some(_))));
        checked
            && self.inner.plan().is_some_and(|plan| {
                plan.profile == Profile::Axmc
                    && !plan.entries.iter().any(|entry| entry.os == Some(Os::Macos))
            })
    }

    fn image(&self) -> Option<ImageInfo> {
        let (name, check) = self.inner.image.as_ref()?;
        let lines = status_fields(name, check.as_ref(), self.now)
            .into_iter()
            .filter(|(field, _)| *field != "warning")
            .map(|(name, value)| ImageLine {
                name: name.to_string(),
                value,
            })
            .collect();
        let warnings = check
            .as_ref()
            .map(|check| {
                freshness_findings(check, self.now)
                    .iter()
                    .map(warning)
                    .collect()
            })
            .unwrap_or_default();
        Some(ImageInfo {
            name: name.clone(),
            lines,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::image::check::{ImageCheck, date_seconds};
    use crate::image::runner::release;
    use crate::profile::Profile;
    use crate::token_store::TokenStore;
    use crate::validate::Plan;

    fn entry() -> Entry {
        Entry {
            path: String::new(),
            index: 0,
            target: PoolTarget::Repository {
                owner: "owner".to_string(),
                repository: "repository".to_string(),
            },
            name: "pool".to_string(),
            scale_set: None,
            slots: 2,
            token_path: None,
            labels: Vec::new(),
            cpus: 1.0,
            memory_gb: 8,
            volumes: Vec::new(),
            diagnostics: false,
            diagnostic_directory: None,
            diagnostic_raw_records: false,
            os: Some(crate::profile::Os::Macos),
            disk_gb: Some(50),
        }
    }

    fn runners(board: &Board) -> Vec<RunnerInfo> {
        snapshot(board, None)
            .pools
            .into_iter()
            .next()
            .unwrap()
            .runners
    }

    fn snapshot(board: &Board, macos_golden: Option<Option<String>>) -> Snapshot {
        snapshot_with(
            board,
            macos_golden,
            entry(),
            &BTreeMap::new(),
            &StoreTokens::new(None, Duration::ZERO),
        )
    }

    fn snapshot_with(
        board: &Board,
        macos_golden: Option<Option<String>>,
        entry: Entry,
        listeners: &BTreeMap<String, ListenerView>,
        tokens: &StoreTokens,
    ) -> Snapshot {
        let mut inner = running_with(vec![entry]);
        inner.macos_golden = macos_golden;
        snapshot_of(&inner, board, listeners, tokens)
    }

    /// a running agent whose configuration in use holds `entries`.
    fn running_with(entries: Vec<Entry>) -> Inner {
        let mut inner = Inner::new(Phase::Running);
        inner.loaded = Some(Loaded {
            file: FileStatus::Valid,
            in_use: Some(crate::host_config::InUse {
                origin: Origin::File,
                plan: Plan {
                    profile: Profile::Axmc,
                    image_name: None,
                    entries,
                    budget: None,
                    settings: None,
                },
                read_at: SystemTime::now(),
            }),
            migration: Migration::None,
            problems: Vec::new(),
        });
        inner
    }

    fn snapshot_of(
        inner: &Inner,
        board: &Board,
        listeners: &BTreeMap<String, ListenerView>,
        tokens: &StoreTokens,
    ) -> Snapshot {
        let retained = Retained::default();
        View {
            version: "test",
            inner,
            config_path: "config.toml",
            board,
            retained: &retained,
            tokens,
            listeners,
            left: &[],
            now: SystemTime::now(),
        }
        .snapshot()
    }

    fn listener_of(owner: &str, repository: &str) -> ListenerView {
        ListenerView {
            logical_name: "pool".to_string(),
            owner: owner.to_string(),
            repository: repository.to_string(),
            scale_set: "axpc-pool".to_string(),
            state: ListenerState::Stopped,
            status: None,
            refused_host: None,
            reason: None,
            statistics: None,
            active_reservations: 0,
            occupied_capacity: 0,
            incomplete_registrations: Vec::new(),
            session_cleanup_incomplete: true,
        }
    }

    /// a token store that holds a token for the repository `owner/repository` only,
    /// and whose latest read of it failed.
    fn tokens_failing_for_the_listener_repository() -> StoreTokens {
        let store = std::sync::Arc::new(crate::token_store::MemoryTokenStore::default());
        let repository = TokenKey::of("owner", "repository");
        store
            .set(
                &repository,
                &crate::runtime::secret::Secret::new("t".to_string()),
            )
            .unwrap();
        let tokens = StoreTokens::new(Some(store.clone()), Duration::ZERO);
        tokens.refresh(
            [&repository, &TokenKey::parse_organization("octo").unwrap()],
            &crate::runtime::fake::MemoryLog::default(),
        );
        store.fail_with(Some("keychain locked"));
        let _ = tokens.read(&repository);
        tokens
    }

    #[test]
    fn an_organization_entry_takes_its_card_from_the_entry_and_not_from_a_same_named_listener() {
        let mut organization = entry();
        organization.target = PoolTarget::Organization {
            organization: "octo".to_string(),
            runner_group: "builders".to_string(),
        };
        let listeners = BTreeMap::from([("pool".to_string(), listener_of("owner", "repository"))]);
        let tokens = tokens_failing_for_the_listener_repository();
        let snapshot = snapshot_with(&Board::default(), None, organization, &listeners, &tokens);
        let card = &snapshot.pools[0];
        assert_eq!(card.repository, "");
        assert_eq!(card.organization.as_deref(), Some("octo"));
        assert_eq!(card.runner_group.as_deref(), Some("builders"));
        assert!(!card.has_token);
        // the cleanup still runs against the repository, so its store error shows
        let on_demand = card.on_demand.as_ref().unwrap();
        assert!(on_demand.cleanup_incomplete);
        assert!(on_demand.store_error_kind.is_some());
    }

    #[test]
    fn a_repository_entry_shows_the_repository_a_waiting_listener_still_serves() {
        let mut edited = entry();
        edited.target = PoolTarget::Repository {
            owner: "owner".to_string(),
            repository: "other".to_string(),
        };
        let listeners = BTreeMap::from([("pool".to_string(), listener_of("owner", "repository"))]);
        let tokens = tokens_failing_for_the_listener_repository();
        let snapshot = snapshot_with(&Board::default(), None, edited, &listeners, &tokens);
        let card = &snapshot.pools[0];
        assert_eq!(card.repository, "owner/repository");
        assert_eq!(card.organization, None);
        assert!(card.has_token);
        assert!(card.on_demand.as_ref().unwrap().store_error_kind.is_some());
    }

    #[test]
    fn an_always_on_entry_keeps_its_labels_while_its_old_listeners_cleanup_is_pending() {
        let labels = platform_and_routing_labels();
        let mut edited = entry();
        edited.labels.clone_from(&labels);
        let listeners = BTreeMap::from([("pool".to_string(), listener_of("owner", "repository"))]);
        let tokens = StoreTokens::new(None, Duration::ZERO);
        let snapshot = snapshot_with(&Board::default(), None, edited, &listeners, &tokens);
        let card = &snapshot.pools[0];
        assert!(card.on_demand.as_ref().unwrap().cleanup_incomplete);
        assert_eq!(card.labels, Some(labels));
    }

    #[test]
    fn a_found_golden_macos_vm_is_an_image_entry_with_its_lines_and_a_check_without_one_is_none() {
        let board = Board::default();
        assert!(snapshot(&board, None).images.is_empty());
        let images = snapshot(
            &board,
            Some(Some(
                "marshal-golden-macos-g1-r9.9.9-20260101000000".to_string(),
            )),
        )
        .images;
        let [image] = images.as_slice() else {
            panic!("{images:?}")
        };
        assert_eq!(image.name, "golden macOS VM");
        let names: Vec<_> = image.lines.iter().map(|line| line.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "name",
                "golden-vm-version",
                "image-built",
                "runner-version",
                "base-published"
            ]
        );
        assert_eq!(
            image.lines[0].value,
            "marshal-golden-macos-g1-r9.9.9-20260101000000"
        );
        assert!(
            image
                .warnings
                .iter()
                .any(|warning| warning.code == "runner_age_unknown")
        );
        let missing = snapshot(&board, Some(None)).images;
        assert_eq!(missing[0].lines[0].value, "missing");
    }

    /// the runner-age warnings of the golden macOS VM's entry in the snapshot of a
    /// view whose clock is `days_after_release` days after the release of runner 2.337.0, as
    /// `(code, days, version)`; a `golden` of `None` is a check that found no golden
    /// macOS VM.
    fn runner_age_warnings(
        golden: Option<&str>,
        days_after_release: u64,
    ) -> Vec<(String, Option<u64>, Option<String>)> {
        let released = date_seconds(release("2.337.0").unwrap().released).unwrap();
        let now = UNIX_EPOCH + Duration::from_secs(released + days_after_release * 86_400);
        let mut inner = Inner::new(Phase::Running);
        inner.macos_golden = Some(golden.map(str::to_string));
        let board = Board::default();
        let retained = Retained::default();
        let tokens = StoreTokens::new(None, Duration::ZERO);
        let snapshot = View {
            version: "test",
            inner: &inner,
            config_path: "config.toml",
            board: &board,
            retained: &retained,
            tokens: &tokens,
            listeners: &BTreeMap::new(),
            left: &[],
            now,
        }
        .snapshot();
        let [image] = snapshot.images.as_slice() else {
            panic!("{:?}", snapshot.images)
        };
        assert_eq!(image.name, "golden macOS VM");
        image
            .warnings
            .iter()
            .filter(|warning| warning.code.starts_with("runner_"))
            .map(|warning| (warning.code.clone(), warning.days, warning.version.clone()))
            .collect()
    }

    #[test]
    fn the_golden_macos_vm_entry_warns_of_its_runner_in_the_linux_golden_vms_age_bands() {
        let golden = Some("marshal-golden-macos-g1-r2.337.0-20260101000000");
        let warnings = |days| runner_age_warnings(golden, days);
        let warning =
            |code: &str, days| (code.to_string(), Some(days), Some("2.337.0".to_string()));
        assert_eq!(warnings(6), []);
        assert_eq!(warnings(7), [warning("runner_may_be_newer", 7)]);
        assert_eq!(warnings(10), [warning("runner_may_be_newer", 10)]);
        assert_eq!(warnings(20), [warning("runner_may_be_newer", 20)]);
        assert_eq!(warnings(21), [warning("runner_old", 21)]);
    }

    /// the golden macOS VM's entry of a view whose clock is `days` after the build
    /// time its name records, 2026-01-01.
    fn golden_entry_after(golden: Option<&str>, days: u64) -> ImageInfo {
        let midnight = date_seconds("2026-01-01").unwrap();
        golden_entry_at(golden, midnight + days * 86_400)
    }

    /// the golden macOS VM's entry of a view whose clock reads `now` Unix seconds.
    fn golden_entry_at(golden: Option<&str>, now: u64) -> ImageInfo {
        let mut inner = Inner::new(Phase::Running);
        inner.macos_golden = Some(golden.map(str::to_string));
        let board = Board::default();
        let retained = Retained::default();
        let tokens = StoreTokens::new(None, Duration::ZERO);
        let snapshot = View {
            version: "test",
            inner: &inner,
            config_path: "config.toml",
            board: &board,
            retained: &retained,
            tokens: &tokens,
            listeners: &BTreeMap::new(),
            left: &[],
            now: UNIX_EPOCH + Duration::from_secs(now),
        }
        .snapshot();
        let [image] = snapshot.images.as_slice() else {
            panic!("{:?}", snapshot.images)
        };
        image.clone()
    }

    fn image_built(image: &ImageInfo) -> Option<&str> {
        image
            .lines
            .iter()
            .find(|line| line.name == "image-built")
            .map(|line| line.value.as_str())
    }

    const BUILT_2026_01_01: &str = "marshal-golden-macos-g1-r2.337.0-20260101000000";

    #[test]
    fn the_golden_macos_vm_entry_reports_its_build_age_in_the_words_of_the_linux_entry() {
        let after = |days| golden_entry_after(Some(BUILT_2026_01_01), days);
        assert_eq!(image_built(&after(0)), Some("0 days ago"));
        assert_eq!(image_built(&after(5)), Some("5 days ago"));
        assert_eq!(image_built(&golden_entry_after(None, 5)), Some("unknown"));
        let unreadable = "marshal-golden-macos-g1-r2.337.0-20261301000000";
        assert_eq!(
            image_built(&golden_entry_after(Some(unreadable), 5)),
            Some("unknown")
        );
    }

    #[test]
    fn the_snapshots_build_age_counts_24_hour_days_from_the_name_not_calendar_dates() {
        // built at 23:00 on 2026-01-01
        let golden = Some("marshal-golden-macos-g1-r2.337.0-20260101230000");
        let built = date_seconds("2026-01-01").unwrap() + 23 * 3600;
        let after =
            |seconds| image_built(&golden_entry_at(golden, built + seconds)).map(str::to_string);
        assert_eq!(after(2 * 3600).as_deref(), Some("0 days ago"));
        assert_eq!(after(86_400 - 1).as_deref(), Some("0 days ago"));
        assert_eq!(after(86_400).as_deref(), Some("1 days ago"));
    }

    #[test]
    fn the_golden_macos_vm_entry_warns_image_old_from_7_days_of_build_age_with_its_days() {
        let old = |days| -> Vec<Option<u64>> {
            golden_entry_after(Some(BUILT_2026_01_01), days)
                .warnings
                .iter()
                .filter(|warning| warning.code == "image_old")
                .map(|warning| warning.days)
                .collect()
        };
        assert_eq!(old(6), []);
        for days in [7, 20, 21] {
            assert_eq!(old(days), [Some(days)]);
        }
    }

    /// the snapshot's images of an agent on `profile` that runs `os` pools and whose
    /// image check found `check`, or has not run.
    fn images_of(profile: Profile, os: Os, check: Option<ImageCheck>) -> Vec<ImageInfo> {
        let mut pool = entry();
        pool.os = Some(os);
        let mut inner = running_with(vec![pool]);
        if let Some(loaded) = &mut inner.loaded
            && let Some(in_use) = &mut loaded.in_use
        {
            in_use.plan.profile = profile;
        }
        inner.image = Some(("image".to_string(), check));
        snapshot_of(
            &inner,
            &Board::default(),
            &BTreeMap::new(),
            &StoreTokens::new(None, Duration::ZERO),
        )
        .images
    }

    #[test]
    fn a_tart_host_with_no_macos_pool_lists_its_golden_macos_vm_as_not_used_once_checked() {
        let images = images_of(Profile::Axmc, Os::Linux, Some(ImageCheck::Missing));
        let [linux, macos] = images.as_slice() else {
            panic!("{images:?}")
        };
        assert_eq!(linux.name, "image");
        assert_eq!(macos.name, "golden macOS VM");
        assert_eq!(
            macos.lines,
            [ImageLine {
                name: "golden-vm-version".to_string(),
                value: "not used, no macOS pool".to_string(),
            }]
        );
        assert_eq!(macos.warnings, []);
    }

    #[test]
    fn the_golden_macos_vm_is_not_called_unused_before_the_check_or_with_a_macos_pool_or_on_docker()
    {
        let names = |images: Vec<ImageInfo>| -> Vec<String> {
            images.into_iter().map(|image| image.name).collect()
        };
        assert_eq!(names(images_of(Profile::Axmc, Os::Linux, None)), ["image"]);
        assert_eq!(
            names(images_of(
                Profile::Axmc,
                Os::Macos,
                Some(ImageCheck::Missing)
            )),
            ["image"]
        );
        assert_eq!(
            names(images_of(
                Profile::Axpc,
                Os::Linux,
                Some(ImageCheck::Missing)
            )),
            ["image"]
        );
    }

    #[test]
    fn an_unknown_runner_gives_only_an_unknown_age() {
        assert_eq!(
            runner_age_warnings(Some("marshal-golden-macos-g1-r9.9.9-20260101000000"), 10),
            [("runner_age_unknown".to_string(), None, None)]
        );
    }

    #[test]
    fn a_missing_golden_macos_vm_gives_no_runner_warning() {
        assert_eq!(runner_age_warnings(None, 10), []);
    }

    #[test]
    fn a_held_slot_is_the_runner_state_held_with_its_reason() {
        let board = Board::default();
        board.set_slot("pool slot 1", SlotState::Held("no disk".to_string()));
        board.set_slot("pool slot 2", SlotState::BackingOff("failed".to_string()));
        let runners = runners(&board);
        assert_eq!(runners[0].state, "held");
        assert_eq!(runners[0].reason.as_deref(), Some("no disk"));
        assert_eq!(runners[0].workload, None);
        assert_eq!(runners[1].state, "backing_off");
        assert_eq!(runners[1].reason.as_deref(), Some("failed"));
    }

    #[test]
    fn a_vm_slot_names_its_wait_and_a_vm_workload_carries_its_kind() {
        let board = Board::default();
        board.set_slot("pool slot 1", SlotState::Waiting(HostWait::VmLimit));
        board.set_slot(
            "pool slot 2",
            SlotState::Waiting(HostWait::VmDeletion("marshal-job-pool-2-x".to_string())),
        );
        let waiting = runners(&board);
        assert_eq!(waiting[0].state, "waiting_for_vm_limit");
        assert_eq!(
            waiting[0].reason.as_deref(),
            Some("waiting for the macOS VM limit")
        );
        assert_eq!(
            (
                waiting[0].workload.as_deref(),
                waiting[0].workload_kind.as_deref()
            ),
            (None, None)
        );
        assert_eq!(waiting[1].state, "waiting_for_vm_deletion");
        assert_eq!(waiting[1].workload.as_deref(), Some("marshal-job-pool-2-x"));
        assert_eq!(waiting[1].workload_kind.as_deref(), Some("vm"));

        board.set_slot(
            "pool slot 1",
            SlotState::RunningVm {
                vm: "marshal-job-pool-1-x".to_string(),
                registered: "pool-1-x".to_string(),
            },
        );
        let running = &runners(&board)[0];
        assert_eq!(running.workload.as_deref(), Some("marshal-job-pool-1-x"));
        assert_eq!(running.workload_kind.as_deref(), Some("vm"));
        assert_eq!(running.registered_name.as_deref(), Some("pool-1-x"));
        // a Linux job on axmc runs in a container inside its VM
        board.set_slot("pool slot 1", SlotState::Running("pool-1-x".to_string()));
        let container = &runners(&board)[0];
        assert_eq!(container.workload_kind, None);
        assert_eq!(container.registered_name.as_deref(), Some("pool-1-x"));
    }

    #[test]
    fn only_a_slot_that_holds_a_registered_runner_names_one() {
        let board = Board::default();
        board.set_slot("pool slot 1", SlotState::Registering);
        board.set_slot("pool slot 2", SlotState::Held("no disk".to_string()));
        board.set_slot(
            "pool slot 3",
            SlotState::Waiting(HostWait::VmDeletion("marshal-job-pool-3-x".to_string())),
        );
        assert!(
            runners(&board)
                .iter()
                .all(|runner| runner.registered_name.is_none())
        );
    }

    fn platform_and_routing_labels() -> Vec<String> {
        ["self-hosted", "macOS", "ARM64", "axmc"]
            .map(str::to_string)
            .to_vec()
    }

    #[test]
    fn an_always_on_pool_reports_its_labels_in_every_state_it_is_listed_in() {
        let labels = platform_and_routing_labels();
        let mut always_on = entry();
        always_on.labels.clone_from(&labels);
        let states = [
            ("running", Some(PoolState::Running)),
            ("preparing", Some(PoolState::Preparing)),
            (
                "waiting_for_docker",
                Some(PoolState::WaitingForEngine("not up")),
            ),
            ("skipped", Some(PoolState::Skipped("no token".to_string()))),
            ("stopped", None),
        ];
        for (word, state) in states {
            let board = Board::default();
            if let Some(state) = state {
                board.set_pool("pool", state);
            }
            let snapshot = snapshot_with(
                &board,
                None,
                always_on.clone(),
                &BTreeMap::new(),
                &StoreTokens::new(None, Duration::ZERO),
            );
            assert_eq!(snapshot.pools[0].state, word);
            assert_eq!(snapshot.pools[0].labels.as_ref(), Some(&labels), "{word}");
        }
    }

    #[test]
    fn a_pool_reports_the_labels_a_validated_configuration_gave_it_after_the_platform_labels() {
        use crate::validate::validate_toml;
        let config = r#"schema_version = 1
routing_label = "axmc"
[budget]
cpus = 8
memory_gb = 32
disk_gb = 300
[[pool]]
name = "mac"
repository = "o/mac"
os = "macos"
runners = 1
disk_gb = 60
[[pool]]
name = "own"
repository = "o/own"
os = "linux"
labels = ["big", "gpu"]
runners = 1
disk_gb = 40
[[pool]]
name = "default"
repository = "o/default"
os = "linux"
runners = 1
disk_gb = 40
"#;
        let plan = validate_toml(config.as_bytes(), Profile::Axmc, None)
            .outcome
            .unwrap_or_else(|failure| panic!("the configuration is valid: {failure:?}"));
        let inner = running_with(plan.entries);
        let snapshot = snapshot_of(
            &inner,
            &Board::default(),
            &BTreeMap::new(),
            &StoreTokens::new(None, Duration::ZERO),
        );
        let labels = |name: &str| {
            snapshot
                .pools
                .iter()
                .find(|pool| pool.name == name)
                .and_then(|pool| pool.labels.clone())
                .unwrap()
        };
        assert_eq!(labels("mac"), ["self-hosted", "macOS", "ARM64", "axmc"]);
        assert_eq!(
            labels("own"),
            ["self-hosted", "linux", "ARM64", "big", "gpu"]
        );
        assert_eq!(labels("default"), ["self-hosted", "linux", "ARM64", "axmc"]);
    }

    #[test]
    fn an_on_demand_pool_and_a_listeners_cleanup_alone_report_no_labels() {
        let mut on_demand = entry();
        on_demand.scale_set = Some("axmc-pool".to_string());
        on_demand.labels = vec!["axmc-pool".to_string()];
        let tokens = StoreTokens::new(None, Duration::ZERO);
        let snapshot = snapshot_with(
            &Board::default(),
            None,
            on_demand,
            &BTreeMap::new(),
            &tokens,
        );
        assert!(snapshot.pools[0].on_demand.is_some());
        assert_eq!(snapshot.pools[0].labels, None);

        // a listener that still cleans up a pool the file no longer names
        let mut other = entry();
        other.name = "other".to_string();
        let listeners = BTreeMap::from([("pool".to_string(), listener_of("owner", "repository"))]);
        let snapshot = snapshot_with(&Board::default(), None, other, &listeners, &tokens);
        let cleanup = snapshot
            .pools
            .iter()
            .find(|pool| pool.name == "pool")
            .unwrap();
        assert!(cleanup.on_demand.is_some());
        assert_eq!(cleanup.labels, None);
    }

    #[test]
    fn a_pool_an_apply_removes_still_reports_its_labels_while_it_is_listed() {
        let labels = platform_and_routing_labels();
        let mut leaving = entry();
        leaving.labels.clone_from(&labels);
        let mut inner = running_with(Vec::new());
        inner.leaving.push(leaving);
        let board = Board::default();
        board.set_slot("pool slot 1", SlotState::Leaving(LEAVING.to_string()));
        let snapshot = snapshot_of(
            &inner,
            &board,
            &BTreeMap::new(),
            &StoreTokens::new(None, Duration::ZERO),
        );
        assert_eq!(snapshot.pools[0].reason.as_deref(), Some(LEAVING));
        assert_eq!(snapshot.pools[0].labels, Some(labels));
    }
}
