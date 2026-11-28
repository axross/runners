//! an on-demand Linux pool on the Tart backend, with the fake `tart`, `softnet` and `docker`
//! as processes: a runner named for the pool's scale set runs in the job VM of its configured
//! pool and slot, and the job VMs of other pools, lookalikes and the golden and build VMs
//! are left alone at start and at stop.
#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use marshal_cli::profile::Profile;
use marshal_cli::runtime::backend::{
    Backend, ContainerSpec, HostPreparation, HostRequest, JobHost, StopRequest,
};
use marshal_cli::runtime::board::Board;
use marshal_cli::runtime::clock::Clock;
use marshal_cli::runtime::fake::FakeClock;
use marshal_cli::runtime::name::job_container_name;
use marshal_cli::runtime::pool::{PoolSpec, SlotSpec, pools_from_plan};
use marshal_cli::runtime::registration::{JitRequest, Registrar, RegistrationError};
use marshal_cli::runtime::secret::Secret;
use marshal_cli::runtime::worker::{run_slot, stop_channel};
use marshal_cli::validate::{Plan, validate_toml};
use support::rig::{Rig, START_MILLIS, TestClock, golden_name};
use support::{TempDir, slot_spec, write_token_file};

const STAMP: &str = "20240305060708009";
const JIT: &str = "jit-0123456789";
const IMAGE: &str = "actions-runner:local";

/// two pools of one host: `alpha` is on-demand under `axmc-alpha`, `bravo` is always-on.
const TWO_POOLS: &str = r#"schema_version = 1
routing_label = "axmc"

[budget]
cpus = 16
memory_gb = 32
disk_gb = 300

[[pool]]
name = "alpha"
repository = "o/a"
runners = 2
os = "linux"
cpus = 4
memory_gb = 8
disk_gb = 40
scale_set = "axmc-alpha"

[[pool]]
name = "bravo"
repository = "o/b"
runners = 1
os = "linux"
cpus = 3
memory_gb = 6
disk_gb = 30
"#;

fn plan(source: &str) -> Plan {
    validate_toml(source.as_bytes(), Profile::Axmc, None)
        .outcome
        .unwrap_or_else(|failure| panic!("{failure:?}"))
}

fn host(pool: &str, slot: u32) -> JobHost {
    JobHost {
        pool: pool.to_string(),
        slot,
    }
}

fn request(pool: &str, slot: u32) -> HostRequest {
    HostRequest {
        host: host(pool, slot),
        vcpus: 4,
        memory_gb: 8,
        disk_gb: Some(40),
        diagnostic: false,
    }
}

fn job_vm_of(pool: &str, slot: u32) -> String {
    marshal_cli::runtime::tart::names::job_vm_name(pool, slot, TestClock.now())
}

fn runner_name(scale_set: &str, slot: u32) -> String {
    job_container_name(scale_set, slot, TestClock.now())
}

fn spec(name: &str) -> ContainerSpec {
    ContainerSpec {
        name: name.to_string(),
        cpus: "4".to_string(),
        cpuset: "0-3".to_string(),
        memory_gb: 8,
        mounts: Vec::new(),
        image: IMAGE.to_string(),
        run_command: "/home/runner/run.sh".to_string(),
        diagnostic: None,
    }
}

async fn prepared(rig: &Rig, pool: &str, slot: u32) {
    assert_eq!(
        rig.backend.prepare_job_host(&request(pool, slot)).await,
        HostPreparation::Ready,
        "{:?}",
        rig.log.lines()
    );
}

/// runs the container until `act` has finished, once the container exists in its VM.
async fn while_running<A: std::future::Future>(
    rig: &Rig,
    name: &str,
    act: A,
) -> (
    Result<i32, marshal_cli::runtime::backend::BackendError>,
    A::Output,
) {
    let spec = spec(name);
    let jit = Secret::new(JIT.to_string());
    let run = rig.backend.run_container(&spec, &jit);
    let act = async {
        let started = Instant::now();
        while !rig.backend.running_containers().contains(&name.to_string())
            || !rig.containers().contains(&name.to_string())
        {
            assert!(started.elapsed() < Duration::from_secs(10), "it never ran");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        act.await
    };
    tokio::join!(run, act)
}

fn docker_runs(rig: &Rig) -> Vec<Vec<String>> {
    rig.docker_calls()
        .into_iter()
        .map(|call| call.arguments)
        .filter(|arguments| arguments.first().map(String::as_str) == Some("run"))
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn a_runner_named_for_the_scale_set_runs_in_the_job_vm_of_its_configured_pool_and_slot() {
    let rig = Rig::new();
    rig.backend.use_plan(&plan(TWO_POOLS));
    prepared(&rig, "alpha", 1).await;
    prepared(&rig, "bravo", 1).await;
    let name = runner_name("axmc-alpha", 1);
    assert_eq!(name, format!("axmc-alpha-1-{STAMP}"));

    let jit = Secret::new(JIT.to_string());
    let exit = rig.backend.run_container(&spec(&name), &jit).await;
    assert_eq!(exit.unwrap(), 0, "{:?}", rig.log.lines());

    let alpha_vm = job_vm_of("alpha", 1);
    let bravo_vm = job_vm_of("bravo", 1);
    assert_eq!(alpha_vm, format!("marshal-job-alpha-1-{STAMP}"));
    let ran_in: Vec<String> = rig
        .tart_calls_of("exec")
        .into_iter()
        .filter(|call| {
            call.arguments
                .iter()
                .any(|argument| argument.contains(&name))
        })
        .flat_map(|call| call.arguments)
        .filter(|argument| argument.starts_with("marshal-job-"))
        .collect();
    assert!(!ran_in.is_empty(), "{:?}", rig.tart_calls());
    assert!(
        ran_in.iter().all(|vm| *vm == alpha_vm),
        "the runner ran outside its pool's VM: {ran_in:?}"
    );
    let mut vms = rig.fake.vm_names();
    vms.sort();
    let mut expected = [golden_name(), alpha_vm, bravo_vm];
    expected.sort();
    assert_eq!(vms, expected, "the pools' VMs keep M1's names");
}

#[tokio::test(flavor = "current_thread")]
async fn a_scale_set_name_binds_only_through_the_plan_and_never_to_another_pools_slot() {
    let rig = Rig::new();
    prepared(&rig, "bravo", 1).await;
    let jit = Secret::new(JIT.to_string());
    let name = runner_name("axmc-alpha", 1);

    // no plan has told the backend which pool the scale set stands for
    let error = rig
        .backend
        .run_container(&spec(&name), &jit)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "no job VM is prepared for the container");

    // the plan names it, but the pool's own slot is not prepared, and bravo's slot 1 is not its
    rig.backend.use_plan(&plan(TWO_POOLS));
    let error = rig
        .backend
        .run_container(&spec(&name), &jit)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "no job VM is prepared for the container");

    // a scale-set name no pool of the plan has binds to nothing
    prepared(&rig, "alpha", 1).await;
    let stranger = runner_name("axmc-stranger", 1);
    let error = rig
        .backend
        .run_container(&spec(&stranger), &jit)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "no job VM is prepared for the container");
    assert!(
        docker_runs(&rig).is_empty(),
        "nothing ran: {:?}",
        rig.docker_calls()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_plan_replaces_the_scale_set_a_pool_answers_to() {
    let rig = Rig::new();
    rig.backend.use_plan(&plan(TWO_POOLS));
    rig.backend
        .use_plan(&plan(&TWO_POOLS.replace("axmc-alpha", "axmc-renamed")));
    prepared(&rig, "alpha", 1).await;
    let jit = Secret::new(JIT.to_string());
    let old = rig
        .backend
        .run_container(&spec(&runner_name("axmc-alpha", 1)), &jit)
        .await;
    assert!(old.is_err());
    let renamed = rig
        .backend
        .run_container(&spec(&runner_name("axmc-renamed", 1)), &jit)
        .await;
    assert_eq!(renamed.unwrap(), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn stop_and_release_reach_the_runner_through_its_configured_pools_vm() {
    let rig = Rig::new();
    rig.backend.use_plan(&plan(TWO_POOLS));
    prepared(&rig, "alpha", 1).await;
    rig.docker_script("run_mode", "hold");
    let name = runner_name("axmc-alpha", 1);
    let vm = job_vm_of("alpha", 1);
    let sequence = async {
        assert_eq!(
            rig.backend.running_containers(),
            std::slice::from_ref(&name)
        );
        rig.backend
            .stop_containers(&StopRequest {
                names: vec![name.clone()],
                grace: Duration::from_secs(7),
                budget: Duration::from_secs(12),
            })
            .await
            .unwrap();
        rig.backend
            .remove_containers(std::slice::from_ref(&name), Duration::from_secs(6))
            .await
            .unwrap();
        rig.backend
            .release_job_host(&host("alpha", 1), Duration::from_secs(10))
            .await
            .unwrap();
    };
    let (exit, ()) = while_running(&rig, &name, sequence).await;
    assert_eq!(exit.unwrap(), 137);
    let calls = rig.tart_calls();
    let position = |wanted: Vec<String>| calls.iter().position(|call| *call == wanted).unwrap();
    let stop = position(
        ["exec", &vm, "docker", "stop", "--time", "7", &name]
            .map(str::to_string)
            .to_vec(),
    );
    let remove = position(
        ["exec", &vm, "docker", "rm", "-f", &name]
            .map(str::to_string)
            .to_vec(),
    );
    let delete = position(["delete", &vm].map(str::to_string).to_vec());
    assert!(stop < remove && remove < delete, "{calls:?}");
    assert_eq!(rig.fake.vm_names(), [golden_name()]);
    assert!(rig.backend.prepared_hosts().is_empty());
}

/// a routing label of `marshal` lets a scale set be `marshal-job-foo`, so its runner's name has
/// the form of pool `foo`'s job VM: a removal of the runner by name must not delete that VM.
#[tokio::test(flavor = "current_thread")]
async fn a_runner_whose_name_has_a_job_vms_form_is_removed_as_a_container_and_never_as_that_vm() {
    let source = TWO_POOLS
        .replace("routing_label = \"axmc\"", "routing_label = \"marshal\"")
        .replace("axmc-alpha", "marshal-job-foo");
    let rig = Rig::new();
    rig.backend.use_plan(&plan(&source));
    let lookalike = job_vm_of("foo", 1);
    rig.fake.seed(&[
        (&golden_name(), "stopped", "local"),
        (&lookalike, "stopped", "local"),
    ]);
    prepared(&rig, "alpha", 1).await;
    rig.docker_script("run_mode", "hold");
    let name = runner_name("marshal-job-foo", 1);
    assert_eq!(name, lookalike, "the runner's name is the VM's name");
    let removal = async {
        rig.backend
            .remove_containers(std::slice::from_ref(&name), Duration::from_secs(6))
            .await
            .unwrap();
        rig.backend
            .release_job_host(&host("alpha", 1), Duration::from_secs(10))
            .await
            .unwrap();
    };
    let (exit, ()) = while_running(&rig, &name, removal).await;
    exit.unwrap();
    assert!(
        rig.fake.vm_names().contains(&lookalike),
        "{:?}",
        rig.tart_calls()
    );
    assert!(
        rig.tart_calls_of("delete")
            .iter()
            .all(|call| call.arguments[1] != lookalike),
        "{:?}",
        rig.tart_calls()
    );
    assert!(
        rig.tart_calls()
            .iter()
            .any(|call| call.first().map(String::as_str) == Some("exec")
                && call.contains(&"rm".to_string())
                && call.contains(&name)),
        "the container was removed in its pool's VM: {:?}",
        rig.tart_calls()
    );
}

/// `TWO_POOLS` under a routing label of `marshal`, with `alpha`'s scale set `marshal-job-foo`
/// and, when `with_foo`, an always-on pool `foo` beside them.
fn lookalike_source(with_foo: bool) -> String {
    let source = TWO_POOLS
        .replace("routing_label = \"axmc\"", "routing_label = \"marshal\"")
        .replace("axmc-alpha", "marshal-job-foo");
    if !with_foo {
        return source;
    }
    format!(
        "{source}\n[[pool]]\nname = \"foo\"\nrepository = \"o/f\"\nrunners = 1\nos = \"linux\"\ncpus = 3\nmemory_gb = 6\ndisk_gb = 30\n"
    )
}

fn deleted_vms(rig: &Rig) -> Vec<String> {
    rig.tart_calls_of("delete")
        .iter()
        .map(|call| call.arguments[1].clone())
        .collect()
}

/// a removal that comes before the runner started, as after a launch that failed first, or
/// after the slot's VM was released, reaches no VM by the runner's name.
#[tokio::test(flavor = "current_thread")]
async fn a_runner_named_like_a_job_vm_is_never_torn_down_as_that_vm_before_or_after_its_run() {
    let rig = Rig::new();
    rig.backend.use_plan(&plan(&lookalike_source(false)));
    let lookalike = job_vm_of("foo", 1);
    rig.fake.seed(&[
        (&golden_name(), "stopped", "local"),
        (&lookalike, "stopped", "local"),
    ]);
    let name = runner_name("marshal-job-foo", 1);
    assert_eq!(name, lookalike, "the runner's name is the VM's name");
    let remove = || {
        rig.backend
            .remove_containers(std::slice::from_ref(&name), Duration::from_secs(6))
    };

    // the runner never started
    prepared(&rig, "alpha", 1).await;
    remove().await.unwrap();
    assert!(rig.fake.vm_names().contains(&lookalike));

    // the slot's own VM is released, and the removal comes after it
    rig.backend
        .release_job_host(&host("alpha", 1), Duration::from_secs(10))
        .await
        .unwrap();
    remove().await.unwrap();
    assert!(rig.fake.vm_names().contains(&lookalike));
    assert!(
        !deleted_vms(&rig).contains(&lookalike),
        "{:?}",
        rig.tart_calls()
    );
}

/// when a configured pool `foo` is the one the name's VM form names, a VM of this run that a
/// slot holds is still never deleted by the removal of that name.
#[tokio::test(flavor = "current_thread")]
async fn a_removal_by_a_runners_name_spares_the_live_vm_of_the_pool_its_form_names() {
    let rig = Rig::new();
    rig.backend.use_plan(&plan(&lookalike_source(true)));
    rig.fake.seed(&[(&golden_name(), "stopped", "local")]);
    prepared(&rig, "foo", 1).await;
    let live = rig.backend.host_vm(&host("foo", 1)).unwrap();
    let name = runner_name("marshal-job-foo", 1);
    assert_eq!(name, live, "the runner's name is the live VM's name");
    rig.backend
        .remove_containers(std::slice::from_ref(&name), Duration::from_secs(6))
        .await
        .unwrap();
    assert!(rig.fake.vm_names().contains(&live));
    assert!(!deleted_vms(&rig).contains(&live), "{:?}", rig.tart_calls());
}

/// the control: with the same name, a VM of the configured pool `foo` that no slot of this
/// run holds is a leftover and is deleted, so a scale set's name hides no pool's leftover.
#[tokio::test(flavor = "current_thread")]
async fn a_leftover_vm_of_a_configured_pool_is_still_deleted_beside_a_lookalike_scale_set() {
    let rig = Rig::new();
    rig.backend.use_plan(&plan(&lookalike_source(true)));
    let leftover = job_vm_of("foo", 1);
    rig.fake.seed(&[
        (&golden_name(), "stopped", "local"),
        (&leftover, "stopped", "local"),
    ]);
    rig.backend
        .remove_containers(std::slice::from_ref(&leftover), Duration::from_secs(6))
        .await
        .unwrap();
    assert!(!rig.fake.vm_names().contains(&leftover));
    assert_eq!(rig.fake.vm_names(), [golden_name()]);
}

/// the control for an ordinary name: a job VM that a slot still holds, as after a release
/// that failed, is deleted when it is listed for cleanup, as it is on a host with no
/// on-demand pool.
#[tokio::test(flavor = "current_thread")]
async fn a_held_vm_with_an_ordinary_name_is_still_deleted_when_it_is_removed_by_name() {
    let rig = Rig::new();
    rig.backend.use_plan(&plan(TWO_POOLS));
    rig.fake.seed(&[(&golden_name(), "stopped", "local")]);
    prepared(&rig, "bravo", 1).await;
    let held = rig.backend.host_vm(&host("bravo", 1)).unwrap();
    assert_eq!(held, job_vm_of("bravo", 1));
    assert!(rig.fake.vm_names().contains(&held));
    rig.backend
        .remove_containers(std::slice::from_ref(&held), Duration::from_secs(6))
        .await
        .unwrap();
    assert!(
        !rig.fake.vm_names().contains(&held),
        "{:?}",
        rig.tart_calls()
    );
    assert!(deleted_vms(&rig).contains(&held));
}

fn pools_with_tokens(scratch: &TempDir, plan: &Plan) -> Vec<PoolSpec> {
    let mut pools = pools_from_plan(plan).unwrap();
    for pool in &mut pools {
        let token_path = scratch.path().join(format!("{}.token", pool.name));
        write_token_file(&token_path, b"ghp_token\n");
        pool.token_path = Some(token_path);
    }
    pools
}

#[tokio::test(flavor = "current_thread")]
async fn start_deletes_only_the_configured_pools_own_job_vms_whatever_its_scale_set() {
    let rig = Rig::new();
    let golden = golden_name();
    let leftovers = [
        // the on-demand pool's earlier always-on VMs and the always-on pool's, by logical name
        format!("marshal-job-alpha-1-{STAMP}"),
        format!("marshal-job-alpha-2-{STAMP}"),
        format!("marshal-job-bravo-1-{STAMP}"),
    ];
    let kept = [
        golden,
        format!("marshal-build-linux-{STAMP}"),
        // another pool's, and pools named like the scale set and like a prefix of it
        format!("marshal-job-charlie-1-{STAMP}"),
        format!("marshal-job-axmc-alpha-1-{STAMP}"),
        format!("marshal-job-axmc-alpha-extra-1-{STAMP}"),
        format!("marshal-job-axmc-1-{STAMP}"),
        // a runner's name is no VM name, and neither is a pool prefix of one
        format!("axmc-alpha-1-{STAMP}"),
        format!("marshal-job-alpha-extra-1-{STAMP}"),
        "marshal-job-alpha-1-nonsense".to_string(),
        "someone-elses-vm".to_string(),
    ];
    let cached = format!("marshal-job-alpha-9-{STAMP}");
    let mut vms: Vec<(&str, &str, &str)> = kept
        .iter()
        .map(|name| (name.as_str(), "stopped", "local"))
        .collect();
    vms.extend(
        leftovers
            .iter()
            .map(|name| (name.as_str(), "stopped", "local")),
    );
    vms.push((&cached, "stopped", "OCI"));
    rig.fake.seed(&vms);

    let scratch = TempDir::new();
    let plan = plan(TWO_POOLS);
    rig.backend.use_plan(&plan);
    let board = Board::default();
    let prepared = support::prepare_pools(
        &rig.backend,
        pools_with_tokens(&scratch, &plan),
        &*rig.log,
        &board,
    )
    .await
    .unwrap();
    assert_eq!(prepared.len(), 2);

    let mut left = rig.fake.vm_names();
    left.sort();
    let mut expected: Vec<String> = kept.to_vec();
    expected.push(cached);
    expected.sort();
    assert_eq!(left, expected);
    for name in &leftovers {
        assert!(
            rig.log.lines().contains(&format!(
                "WARN: Deleting job VM '{name}' left over from an earlier run."
            )),
            "{:?}",
            rig.log.lines()
        );
    }
    let deleted: Vec<String> = rig
        .tart_calls_of("delete")
        .into_iter()
        .map(|call| call.arguments[1].clone())
        .collect();
    assert!(
        deleted.iter().all(|vm| leftovers.contains(vm)),
        "{deleted:?}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_pool_changed_to_on_demand_still_loses_its_old_always_on_vms_and_nothing_more() {
    let rig = Rig::new();
    let old = format!("marshal-job-alpha-1-{STAMP}");
    let neighbour = format!("marshal-job-bravo-2-{STAMP}");
    rig.fake.seed(&[
        (&golden_name(), "stopped", "local"),
        (&old, "stopped", "local"),
        (&neighbour, "stopped", "local"),
    ]);
    let scratch = TempDir::new();
    // only alpha is configured: its VMs go, a pool no longer configured keeps its own
    let source = TWO_POOLS
        .split("[[pool]]\nname = \"bravo\"")
        .next()
        .unwrap()
        .to_string();
    let plan = plan(&source);
    rig.backend.use_plan(&plan);
    let board = Board::default();
    support::prepare_pools(
        &rig.backend,
        pools_with_tokens(&scratch, &plan),
        &*rig.log,
        &board,
    )
    .await
    .unwrap();
    let mut left = rig.fake.vm_names();
    left.sort();
    let mut expected = vec![golden_name(), neighbour];
    expected.sort();
    assert_eq!(left, expected);
}

/// answers every request, naming the runner it was asked for, and asks for the stop at the
/// `stop_on`th.
struct Recorder {
    stop: tokio::sync::watch::Sender<bool>,
    stop_on: usize,
    names: RefCell<Vec<String>>,
}

impl Registrar for Recorder {
    async fn request_jit(&self, request: &JitRequest<'_>) -> Result<Secret, RegistrationError> {
        self.names.borrow_mut().push(request.name.to_string());
        if self.names.borrow().len() >= self.stop_on {
            let _ = self.stop.send(true);
        }
        Ok(Secret::new(JIT.to_string()))
    }
}

fn on_demand_slot(scratch: &TempDir) -> SlotSpec {
    let mut slot = slot_spec(scratch.write_token("token", b"ghp_slottoken\n"));
    slot.scale_set = Some("axmc-example".to_string());
    slot.cpus = "4".to_string();
    slot.cpu_count = 4;
    slot.cpu_offset = 0;
    slot.memory_gb = 16;
    slot.disk_gb = Some(60);
    slot.mounts = Vec::new();
    slot
}

#[tokio::test(flavor = "current_thread")]
async fn a_slot_cycle_registers_the_scale_set_name_and_runs_it_in_its_pools_vm_then_deletes_the_vm()
{
    let rig = Rig::new();
    let source = "schema_version = 1\nrouting_label = \"axmc\"\n[budget]\ncpus = 8\nmemory_gb = 32\ndisk_gb = 200\n[[pool]]\nname = \"example-repo-one\"\nrepository = \"o/r\"\nrunners = 2\nos = \"linux\"\ncpus = 4\nmemory_gb = 16\ndisk_gb = 60\nscale_set = \"axmc-example\"\n";
    rig.backend.use_plan(&plan(source));
    let scratch = TempDir::new();
    let slot = on_demand_slot(&scratch);
    let (stop, receiver) = stop_channel();
    let clock = FakeClock::at(START_MILLIS);
    clock.stop_after(1, stop.clone());
    let recorder = Recorder {
        stop,
        stop_on: 2,
        names: RefCell::new(Vec::new()),
    };
    let board = Board::default();
    run_slot(
        &slot,
        &rig.backend,
        &clock,
        &recorder,
        &*rig.log,
        &board,
        receiver,
    )
    .await;

    let registered = recorder.names.into_inner();
    assert_eq!(registered[0], format!("axmc-example-2-{STAMP}"));
    let vm = support::rig::job_vm();
    assert_eq!(vm, format!("marshal-job-example-repo-one-2-{STAMP}"));
    let ran = rig
        .tart_calls_of("exec")
        .into_iter()
        .any(|call| call.arguments.contains(&vm) && call.arguments.contains(&registered[0]));
    assert!(
        ran,
        "the runner ran in its pool's VM: {:?}",
        rig.tart_calls()
    );
    assert_eq!(rig.fake.vm_names(), [golden_name()]);
    assert!(rig.backend.prepared_hosts().is_empty());
    assert!(
        rig.log
            .lines()
            .iter()
            .any(|line| line.contains(&format!("starting container axmc-example-2-{STAMP}"))),
        "{:?}",
        rig.log.lines()
    );
}
