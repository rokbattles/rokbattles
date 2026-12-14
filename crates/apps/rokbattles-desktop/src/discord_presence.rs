//! Discord associates presence with the IPC connection and clears it on process exit.

use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use discord_rich_presence::{
    DiscordIpc, DiscordIpcClient,
    activity::{Activity, ActivityType, Assets, Button},
    error::Error,
};

// Discord supplies the title from the registered ROK Battles application.
const APPLICATION_ID: &str = "1422690038264631466";
const LOGO_URL: &str = "https://cdn.discordapp.com/app-icons/1422690038264631466/89cacb6e0d7d2ce6e167aebf1b6fdd82.png?size=256";

fn activity() -> Activity<'static> {
    Activity::new()
        .activity_type(ActivityType::Playing)
        .assets(Assets::new().large_image(LOGO_URL).large_text("ROK Battles"))
        .buttons(vec![Button::new("Get ROK Battles", crate::shell::APP_URL)])
}

pub(crate) struct Presence(Sender<bool>);

impl Presence {
    pub(crate) fn start(enabled: bool) -> Self {
        let (sender, changes) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("discord-presence".into())
            .spawn(move || run(changes, enabled));
        if let Err(error) = worker {
            eprintln!("Could not start Discord presence: {error}");
        }
        Self(sender)
    }

    pub(crate) fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        self.0.send(enabled).map_err(|error| format!("Discord presence is unavailable: {error}"))
    }
}

fn run(changes: Receiver<bool>, mut enabled: bool) {
    let mut client: Option<DiscordIpcClient> = None;
    loop {
        if !enabled {
            if let Some(mut connection) = client.take() {
                connection.clear_activity().unwrap_or(());
            }
            let Ok(next) = changes.recv() else { return };
            enabled = next;
            continue;
        }

        if client.is_none() {
            let mut connection = DiscordIpcClient::new(APPLICATION_ID);
            if connection.connect().is_ok() {
                // The user may have disabled sharing during the handshake.
                if let Ok(next) = changes.try_recv() {
                    enabled = next;
                    continue;
                }
                if connection.set_activity(activity()).is_ok()
                    && read_response(&mut connection).is_ok()
                {
                    client = Some(connection);
                }
            }
        }

        // A settings change interrupts the retry delay, even when Discord is offline.
        match changes.recv_timeout(Duration::from_secs(15)) {
            Ok(next) => enabled = next,
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                if let Some(connection) = &mut client
                    && ping(connection).is_err()
                {
                    client = None;
                }
            }
        }
    }
}

fn ping(client: &mut DiscordIpcClient) -> Result<(), Error> {
    client.send(serde_json::json!({}), 3)?;
    read_response(client)
}

fn read_response(client: &mut DiscordIpcClient) -> Result<(), Error> {
    loop {
        let (opcode, payload) = client.recv()?;
        match opcode {
            3 => client.send(payload, 4)?, // Answer Discord's ping.
            2 => return Err(Error::NotConnected),
            1 if payload.get("evt").is_some_and(|event| event == "ERROR") => {
                return Err(Error::NotConnected);
            }
            _ => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_only_branding_and_a_single_site_button() {
        assert_eq!(
            serde_json::to_value(activity()).expect("serialize activity"),
            serde_json::json!({
                "type": 0,
                "assets": {"large_image": LOGO_URL, "large_text": "ROK Battles"},
                "buttons": [{"label": "Get ROK Battles", "url": "https://rokbattles.com/"}]
            })
        );
    }
}
