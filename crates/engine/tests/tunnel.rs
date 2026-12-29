//! Dynamic channels over UDP, in our copy of `ironrdp-dvc`: see `vendor/ironrdp-dvc/CHANGES-RUSTY-RDC.md`.

use ironrdp_core::encode_vec;
use ironrdp_dvc::pdu::{
    CapabilitiesRequestPdu, CapsVersion, ClosePdu, DataPdu, DrdynvcDataPdu, DrdynvcServerPdu, SoftSyncChannelList,
    SoftSyncRequestPdu, SoftSyncTunnelType,
};
use ironrdp_dvc::{DrdynvcClient, DvcClientProcessor, DvcMessage, DvcProcessor};
use ironrdp_pdu::PduResult;
use ironrdp_svc::SvcProcessor as _;

const LISTED: u32 = 7;
/// Opened over TCP after the server chose what goes over UDP, as the sound of Windows is.
const UNLISTED: u32 = 10;

#[derive(Default)]
struct Recorder(Vec<Vec<u8>>);

ironrdp_core::impl_as_any!(Recorder);

impl DvcProcessor for Recorder {
    fn channel_name(&self) -> &str {
        "test"
    }

    fn start(&mut self, _: u32) -> PduResult<Vec<DvcMessage>> {
        Ok(Vec::new())
    }

    fn process(&mut self, _: u32, payload: &[u8]) -> PduResult<Vec<DvcMessage>> {
        self.0.push(payload.to_vec());
        Ok(Vec::new())
    }
}

impl DvcClientProcessor for Recorder {}

fn client() -> DrdynvcClient {
    let mut client = DrdynvcClient::new();
    tell(
        &mut client,
        DrdynvcServerPdu::Capabilities(CapabilitiesRequestPdu::new(CapsVersion::V3, None)),
    );
    client
        .attach_established_dynamic_channel(LISTED, Recorder::default())
        .unwrap();
    client.enable_soft_sync_tunnel(SoftSyncTunnelType::RELIABLE_UDP);
    tell(
        &mut client,
        DrdynvcServerPdu::SoftSyncRequest(SoftSyncRequestPdu::new(vec![SoftSyncChannelList::new(
            SoftSyncTunnelType::RELIABLE_UDP,
            vec![LISTED],
        )])),
    );
    client
        .attach_established_dynamic_channel(UNLISTED, Recorder::default())
        .unwrap();
    client
}

fn tell(client: &mut DrdynvcClient, message: DrdynvcServerPdu) {
    client.process(&encode_vec(&message).unwrap()).unwrap();
}

fn data(channel: u32, bytes: &[u8]) -> DrdynvcServerPdu {
    DrdynvcServerPdu::Data(DrdynvcDataPdu::Data(DataPdu::new(channel, bytes.to_vec())))
}

fn over_udp(client: &mut DrdynvcClient, channel: u32, bytes: &[u8]) {
    client
        .process_tunnel(
            SoftSyncTunnelType::RELIABLE_UDP,
            &encode_vec(&data(channel, bytes)).unwrap(),
        )
        .expect("the session goes on");
}

fn received(client: &DrdynvcClient, channel: u32) -> &[Vec<u8>] {
    &client.get_dvc_by_channel_id::<Recorder>(channel).unwrap().processor().0
}

#[test]
fn the_first_sound_over_udp_does_not_end_the_session() {
    let mut client = client();
    over_udp(&mut client, UNLISTED, &[1]);
    // The server may go on over either.
    tell(&mut client, data(UNLISTED, &[2]));
    over_udp(&mut client, UNLISTED, &[3]);
    over_udp(&mut client, LISTED, &[4]);
    assert_eq!(received(&client, UNLISTED), [[1], [2], [3]]);
    assert_eq!(received(&client, LISTED), [[4]]);
}

#[test]
fn late_data_of_a_closed_channel_does_not_end_the_session() {
    let mut client = client();
    for channel in [UNLISTED, LISTED] {
        tell(&mut client, DrdynvcServerPdu::Close(ClosePdu::new(channel)));
        over_udp(&mut client, channel, &[1]);
    }
}
