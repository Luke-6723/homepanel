use std::{
    collections::HashSet,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use homepanel_protocol::{SecretText, areas::remote_access::PublicEndpoint};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::database::DatabaseError;

pub const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE remote_access_setup (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        interface TEXT NOT NULL,
        host TEXT NOT NULL,
        port INTEGER NOT NULL,
        ipv4_network TEXT NOT NULL,
        ipv6_network TEXT,
        private_key TEXT NOT NULL,
        is_enabled INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE remote_access_devices (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        public_key TEXT NOT NULL UNIQUE,
        number INTEGER NOT NULL UNIQUE,
        host TEXT NOT NULL,
        port INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        last_contact INTEGER
    ) STRICT;
",
    "
    CREATE TABLE remote_access_revoked (
        public_key TEXT PRIMARY KEY
    ) STRICT;
",
];

/// The server is number 1 in its range, and devices are 2 to 254.
pub const SERVER_NUMBER: u8 = 1;
const DEVICE_NUMBERS: std::ops::RangeInclusive<u8> = 2..=254;

#[derive(Clone, Debug)]
pub struct Setup {
    pub interface: String,
    pub endpoint: PublicEndpoint,
    pub ipv4_network: Ipv4Addr,
    pub ipv6_network: Option<Ipv6Addr>,
    /// The server's own key. Devices' private keys are never stored.
    pub private_key: SecretText,
    pub is_enabled: bool,
}

impl Setup {
    pub fn ipv4_address_of(&self, number: u8) -> Ipv4Addr {
        let [first, second, third, _] = self.ipv4_network.octets();

        Ipv4Addr::new(first, second, third, number)
    }

    pub fn addresses_of(&self, number: u8) -> Vec<IpAddr> {
        let mut addresses = vec![IpAddr::V4(self.ipv4_address_of(number))];
        if let Some(network) = self.ipv6_network {
            let address = u128::from(network) | u128::from(number);
            addresses.push(IpAddr::V6(Ipv6Addr::from(address)));
        }

        addresses
    }

    pub fn networks(&self) -> Vec<String> {
        let mut networks = vec![format!("{}/24", self.ipv4_network)];
        networks.extend(self.ipv6_network.map(|network| format!("{network}/64")));

        networks
    }
}

#[derive(Clone, Debug)]
pub struct StoredDevice {
    pub id: i64,
    pub name: String,
    pub public_key: String,
    pub number: u8,
    pub endpoint: PublicEndpoint,
    pub created_at: i64,
    pub last_contact: Option<i64>,
}

/// Everything that decides what the interface's files hold.
#[derive(Clone, Debug)]
pub struct Stored {
    pub setup: Setup,
    pub devices: Vec<StoredDevice>,
}

impl Stored {
    pub fn free_number(&self) -> Option<u8> {
        DEVICE_NUMBERS
            .into_iter()
            .find(|number| !self.devices.iter().any(|device| device.number == *number))
    }
}

pub fn load(connection: &Connection) -> Result<Option<Stored>, DatabaseError> {
    let setup = connection
        .query_row(
            "SELECT interface, host, port, ipv4_network, ipv6_network, private_key, is_enabled
             FROM remote_access_setup",
            [],
            read_setup,
        )
        .optional()?;
    let Some(setup) = setup else {
        return Ok(None);
    };

    let mut statement = connection.prepare(
        "SELECT id, name, public_key, number, host, port, created_at, last_contact
         FROM remote_access_devices ORDER BY number",
    )?;
    let devices = statement
        .query_map([], read_device)?
        .collect::<Result<_, _>>()?;

    Ok(Some(Stored { setup, devices }))
}

fn read_setup(row: &Row<'_>) -> rusqlite::Result<Setup> {
    let ipv6_network: Option<String> = row.get(4)?;

    Ok(Setup {
        interface: row.get(0)?,
        endpoint: PublicEndpoint {
            host: row.get(1)?,
            port: row.get(2)?,
        },
        ipv4_network: parse_column(3, &row.get::<_, String>(3)?)?,
        ipv6_network: ipv6_network
            .map(|network| parse_column(4, &network))
            .transpose()?,
        private_key: SecretText::new(row.get(5)?),
        is_enabled: row.get(6)?,
    })
}

fn parse_column<T>(column: usize, text: &str) -> rusqlite::Result<T>
where
    T: std::str::FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    text.parse().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

fn read_device(row: &Row<'_>) -> rusqlite::Result<StoredDevice> {
    Ok(StoredDevice {
        id: row.get(0)?,
        name: row.get(1)?,
        public_key: row.get(2)?,
        number: row.get(3)?,
        endpoint: PublicEndpoint {
            host: row.get(4)?,
            port: row.get(5)?,
        },
        created_at: row.get(6)?,
        last_contact: row.get(7)?,
    })
}

pub fn save_setup(connection: &Connection, setup: &Setup) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT OR REPLACE INTO remote_access_setup
             (id, interface, host, port, ipv4_network, ipv6_network, private_key, is_enabled)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            setup.interface,
            setup.endpoint.host,
            setup.endpoint.port,
            setup.ipv4_network.to_string(),
            setup.ipv6_network.map(|network| network.to_string()),
            setup.private_key.expose(),
            setup.is_enabled,
        ],
    )?;

    Ok(())
}

/// The database chooses the id.
pub fn add_device(connection: &Connection, device: &StoredDevice) -> Result<(), DatabaseError> {
    connection.execute(
        "INSERT INTO remote_access_devices (name, public_key, number, host, port, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            device.name,
            device.public_key,
            device.number,
            device.endpoint.host,
            device.endpoint.port,
            device.created_at,
        ],
    )?;

    Ok(())
}

/// Remembers the key for good, because an old file may still list it.
pub fn revoke_device(
    connection: &mut Connection,
    device: &StoredDevice,
) -> Result<(), DatabaseError> {
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT OR IGNORE INTO remote_access_revoked (public_key) VALUES (?1)",
        params![device.public_key],
    )?;
    transaction.execute(
        "DELETE FROM remote_access_devices WHERE id = ?1",
        params![device.id],
    )?;

    Ok(transaction.commit()?)
}

pub fn revoked_keys(connection: &Connection) -> Result<HashSet<String>, DatabaseError> {
    let mut statement = connection.prepare("SELECT public_key FROM remote_access_revoked")?;
    let keys = statement
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;

    Ok(keys)
}

pub fn save_last_contact(connection: &Connection, id: i64, at: i64) -> Result<(), DatabaseError> {
    connection.execute(
        "UPDATE remote_access_devices SET last_contact = ?2 WHERE id = ?1",
        params![id, at],
    )?;

    Ok(())
}
