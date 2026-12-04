use rikka_proton_api::offload;
use serde::Serialize;

use crate::bootstrap::{RootBootstrap, ShareBootstrap};
use crate::client::DriveClient;
use crate::device::{Device, DeviceSync, DeviceType, OpenedDevice};
use crate::error::{Error, Result};
use crate::identifier::DeviceId;

impl DriveClient {
    pub async fn devices(&self) -> Result<Vec<Device>> {
        Ok(self
            .api()
            .get("drive/devices")
            .send_field_or_default("Devices")
            .await?)
    }

    pub async fn device(&self, id: &DeviceId) -> Result<Device> {
        self.devices()
            .await?
            .into_iter()
            .find(|device| device.id() == id)
            .ok_or_else(|| Error::UnknownDevice(id.clone()))
    }

    pub async fn create_device(&self, name: &str, kind: DeviceType) -> Result<OpenedDevice> {
        let client = self.clone();
        let named = name.to_owned();
        let bootstrap = offload(move || client.bootstrap(&named)).await?;
        let request = CreateDeviceRequest {
            device: NewDevice {
                kind,
                sync: DeviceSync::Off,
            },
            share: bootstrap.share,
            link: bootstrap.root,
        };

        let created: DeviceId = self
            .api()
            .post("drive/devices")
            .json(&request)
            .send_field_at(&["Device", "DeviceID"])
            .await?;

        let device = self.device(&created).await?;
        self.open_device(device).await
    }

    pub async fn open_device(&self, device: Device) -> Result<OpenedDevice> {
        let share = self.open_share(device.share_id()).await?;
        let root = self.root(&share).await?;

        Ok(OpenedDevice::new(device, share, root))
    }
}

#[derive(Debug, Serialize)]
struct CreateDeviceRequest {
    #[serde(rename = "Device")]
    device: NewDevice,
    #[serde(rename = "Share")]
    share: ShareBootstrap,
    #[serde(rename = "Link")]
    link: RootBootstrap,
}

#[derive(Debug, Serialize)]
struct NewDevice {
    #[serde(rename = "Type")]
    kind: DeviceType,
    #[serde(rename = "SyncState")]
    sync: DeviceSync,
}
