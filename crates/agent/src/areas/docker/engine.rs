//! What Docker has: containers, images, volumes and networks.

use std::collections::{BTreeMap, HashMap};

use homepanel_protocol::areas::docker::{Container, ContainerStatus, Image, Network, Volume};
use serde::Deserialize;

use super::api::{Api, ApiError};

const PROJECT: &str = "com.docker.compose.project";
const CONFIG_FILES: &str = "com.docker.compose.project.config_files";
const ANONYMOUS_VOLUME: &str = "com.docker.volume.anonymous";
const BUILT_IN_NETWORKS: [&str; 3] = ["bridge", "host", "none"];
const NO_TAG: &str = "<none>:<none>";

type Labels = HashMap<String, String>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedContainer {
    id: String,
    names: Vec<String>,
    image: String,
    #[serde(rename = "ImageID")]
    image_id: String,
    #[serde(default)]
    ports: Vec<ListedPort>,
    labels: Option<Labels>,
    #[serde(default)]
    mounts: Vec<Mount>,
    network_settings: Option<NetworkSettings>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedPort {
    #[serde(default, rename = "IP")]
    address: String,
    private_port: u16,
    public_port: Option<u16>,
    #[serde(rename = "Type")]
    protocol: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Mount {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NetworkSettings {
    networks: Option<HashMap<String, serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InspectedContainer {
    state: State,
    #[serde(default)]
    restart_count: u32,
    host_config: HostConfig,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct State {
    status: ContainerStatus,
    exit_code: i64,
    #[serde(default)]
    error: String,
    started_at: String,
    finished_at: String,
    health: Option<Health>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Health {
    status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct HostConfig {
    restart_policy: RestartPolicy,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RestartPolicy {
    pub name: String,
    #[serde(default)]
    pub maximum_retry_count: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedImage {
    id: String,
    repo_tags: Option<Vec<String>>,
    size: i64,
    created: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedVolumes {
    volumes: Option<Vec<ListedVolume>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedVolume {
    name: String,
    labels: Option<Labels>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedNetwork {
    name: String,
    driver: String,
    #[serde(rename = "IPAM")]
    addresses: AddressPlan,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AddressPlan {
    config: Option<Vec<AddressRange>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AddressRange {
    subnet: Option<String>,
}

/// A container with what only the agent needs to know about it.
pub struct KnownContainer {
    pub shown: Container,
    pub restart_policy: RestartPolicy,
    pub restart_count: u32,
    /// The compose files it was started from, as compose wrote them down.
    pub config_files: Option<String>,
    image_id: String,
    volumes: Vec<String>,
    networks: Vec<String>,
}

pub fn containers(api: &Api) -> Result<Vec<KnownContainer>, ApiError> {
    let listed: Vec<ListedContainer> = api.get("/containers/json?all=1")?;
    let mut containers = Vec::new();

    for container in listed {
        match api.get(&format!("/containers/{}/json", container.id)) {
            Ok(inspected) => containers.push(describe(container, inspected)),
            // Removed since it was listed.
            Err(error) if error.is_not_found() => {}
            Err(error) => return Err(error),
        }
    }
    containers.sort_by(|first, second| first.shown.name.cmp(&second.shown.name));

    Ok(containers)
}

fn describe(listed: ListedContainer, inspected: InspectedContainer) -> KnownContainer {
    let mut labels = listed.labels.unwrap_or_default();
    let name = listed
        .names
        .first()
        .map_or(listed.id.as_str(), |name| name.trim_start_matches('/'))
        .to_owned();
    let mut ports: Vec<_> = listed.ports.iter().map(describe_port).collect();
    ports.sort();
    ports.dedup();
    let networks = listed
        .network_settings
        .and_then(|settings| settings.networks)
        .unwrap_or_default();
    let state = inspected.state;

    KnownContainer {
        config_files: labels.remove(CONFIG_FILES),
        restart_policy: inspected.host_config.restart_policy,
        restart_count: inspected.restart_count,
        image_id: listed.image_id,
        volumes: listed
            .mounts
            .into_iter()
            .filter(|mount| mount.kind == "volume")
            .map(|mount| mount.name)
            .collect(),
        networks: networks.into_keys().collect(),
        shown: Container {
            id: listed.id,
            name,
            image: listed.image,
            stack: labels.remove(PROJECT),
            status: state.status,
            is_unhealthy: state
                .health
                .is_some_and(|health| health.status == "unhealthy"),
            exit_code: state.exit_code,
            error: state.error,
            started_at: real_time(state.started_at),
            finished_at: real_time(state.finished_at),
            ports,
        },
    }
}

/// Docker writes the year 1 for "never".
fn real_time(time: String) -> Option<String> {
    (!time.starts_with("0001-")).then_some(time)
}

fn describe_port(port: &ListedPort) -> String {
    let inside = format!("{}/{}", port.private_port, port.protocol);
    let Some(public_port) = port.public_port else {
        return inside;
    };
    if matches!(port.address.as_str(), "" | "0.0.0.0" | "::") {
        return format!("{public_port} to {inside}");
    }

    format!("{}:{public_port} to {inside}", port.address)
}

fn names_where(
    containers: &[KnownContainer],
    is_match: impl Fn(&KnownContainer) -> bool,
) -> Vec<String> {
    containers
        .iter()
        .filter(|container| is_match(container))
        .map(|container| container.shown.name.clone())
        .collect()
}

pub fn images(api: &Api, containers: &[KnownContainer]) -> Result<Vec<Image>, ApiError> {
    let listed: Vec<ListedImage> = api.get("/images/json")?;
    let mut images: Vec<_> = listed
        .into_iter()
        .map(|image| {
            let mut tags = image.repo_tags.unwrap_or_default();
            tags.retain(|tag| tag != NO_TAG);
            Image {
                used_by: names_where(containers, |container| container.image_id == image.id),
                id: image.id,
                tags,
                size: image.size,
                created_at: image.created,
            }
        })
        .collect();
    images.sort_by(|first, second| first.tags.cmp(&second.tags));

    Ok(images)
}

fn listed_volumes(api: &Api) -> Result<Vec<ListedVolume>, ApiError> {
    let listed: ListedVolumes = api.get("/volumes")?;

    Ok(listed.volumes.unwrap_or_default())
}

pub fn volumes(api: &Api, containers: &[KnownContainer]) -> Result<Vec<Volume>, ApiError> {
    let mut volumes: Vec<_> = listed_volumes(api)?
        .into_iter()
        .map(|volume| Volume {
            used_by: names_where(containers, |container| {
                container.volumes.contains(&volume.name)
            }),
            stack: volume.labels.and_then(|mut labels| labels.remove(PROJECT)),
            name: volume.name,
        })
        .collect();
    volumes.sort_by(|first, second| first.name.cmp(&second.name));

    Ok(volumes)
}

pub fn networks(api: &Api, containers: &[KnownContainer]) -> Result<Vec<Network>, ApiError> {
    let listed: Vec<ListedNetwork> = api.get("/networks")?;
    let mut networks: Vec<_> = listed
        .into_iter()
        .map(|network| Network {
            is_built_in: BUILT_IN_NETWORKS.contains(&network.name.as_str()),
            used_by: names_where(containers, |container| {
                container.networks.contains(&network.name)
            }),
            subnets: network
                .addresses
                .config
                .unwrap_or_default()
                .into_iter()
                .filter_map(|range| range.subnet)
                .collect(),
            name: network.name,
            driver: network.driver,
        })
        .collect();
    networks.sort_by(|first, second| first.name.cmp(&second.name));

    Ok(networks)
}

/// The volumes that belong to a stack: those compose made for it, and unnamed ones of
/// its containers. A volume from outside the stack is not among them.
pub fn stack_volumes(api: &Api, stack: &str) -> Result<Vec<String>, ApiError> {
    let containers = containers(api)?;
    let is_mounted_by_stack = |name: &String| {
        containers
            .iter()
            .filter(|container| container.shown.stack.as_deref() == Some(stack))
            .any(|container| container.volumes.contains(name))
    };
    let mut names: Vec<_> = listed_volumes(api)?
        .into_iter()
        .filter(|volume| {
            let label = |name: &str| volume.labels.as_ref().and_then(|labels| labels.get(name));
            label(PROJECT).is_some_and(|project| project == stack)
                || (label(ANONYMOUS_VOLUME).is_some() && is_mounted_by_stack(&volume.name))
        })
        .map(|volume| volume.name)
        .collect();
    names.sort();

    Ok(names)
}

/// Every compose stack that has containers, with the files it was started from.
pub fn projects(containers: &[KnownContainer]) -> BTreeMap<String, Option<String>> {
    let mut projects = BTreeMap::new();

    for container in containers {
        if let Some(stack) = &container.shown.stack {
            projects.insert(stack.clone(), container.config_files.clone());
        }
    }

    projects
}
