//! Telegram's error codes in plain words.

use grammers_mtproto::mtp::DeserializeError;
use grammers_mtproto::transport;
use grammers_mtsender::{InvocationError, RpcError};
use huangnotes_remote::RemoteError;

pub const NO_ACCOUNT: &str = "There is no Telegram account for this phone number. Create one in the \
                              Telegram app first, then sign in here.";

pub fn explain(error: InvocationError) -> RemoteError {
    let offline = || RemoteError::Offline("Telegram".into());
    match &error {
        InvocationError::Rpc(error) => refusal(error),
        _ if status(&error) == Some(404) => signed_out(),
        _ if status(&error) == Some(429) => RemoteError::Wait(60),
        InvocationError::Deserialize(
            DeserializeError::UnexpectedConstructor { .. } | DeserializeError::MessageBufferTooSmall,
        )
        | InvocationError::InvalidDc => RemoteError::Other(
            "Telegram sent an answer that this version of HuangNotes can't read. Look for an update.".into(),
        ),
        InvocationError::Authentication(_) => RemoteError::Other(
            "The secure connection to Telegram couldn't be set up. If that keeps happening, \
             something in your network may be interfering with it."
                .into(),
        ),
        _ => offline(),
    }
}

/// The server has never heard of our key, or has forgotten it.
pub fn unknown_key(error: &InvocationError) -> bool {
    status(error) == Some(404)
}

/// Status that comes instead of an answer when the server can't talk at all.
fn status(error: &InvocationError) -> Option<u32> {
    match error {
        InvocationError::Transport(transport::Error::BadStatus { status })
        | InvocationError::Deserialize(DeserializeError::Transport(transport::Error::BadStatus { status })) => {
            Some(*status)
        }
        _ => None,
    }
}

fn signed_out() -> RemoteError {
    RemoteError::SignedOut(
        "Telegram ended this sign-in, perhaps from the list of devices in its app. Connect your \
         Telegram account again."
            .into(),
    )
}

fn refusal(error: &RpcError) -> RemoteError {
    let sentence = match error.name.as_str() {
        "USER_DEACTIVATED" | "USER_DEACTIVATED_BAN" => {
            return RemoteError::SignedOut(
                "Telegram has closed this account. The Telegram app can tell you more.".into(),
            );
        }
        "API_ID_INVALID" | "CONNECTION_API_ID_INVALID" => {
            "Telegram doesn't know this API ID and hash. Copy both again from my.telegram.org."
        }
        "API_ID_PUBLISHED_FLOOD" => {
            "Telegram blocks this API ID because it was made public. Create your own at \
             my.telegram.org."
        }
        "PHONE_NUMBER_INVALID" => {
            "That is not a valid phone number. Enter it with the country code, such as +49 for \
             Germany."
        }
        "PHONE_NUMBER_UNOCCUPIED" => NO_ACCOUNT,
        "PHONE_NUMBER_BANNED" => "Telegram has banned this phone number.",
        "PHONE_NUMBER_FLOOD" | "PHONE_PASSWORD_FLOOD" => {
            "Telegram counted too many sign-in attempts. Try again tomorrow."
        }
        "PHONE_CODE_INVALID" | "PHONE_CODE_EMPTY" | "CODE_INVALID" => {
            "That code isn't right. Compare it with the one Telegram sent."
        }
        "PHONE_CODE_EXPIRED" | "EMAIL_VERIFY_EXPIRED" => "That code has expired. Ask for a new one.",
        "AUTH_RESTART" | "PHONE_CODE_HASH_EMPTY" => "Telegram wants to start over. Ask for a new code.",
        "PASSWORD_HASH_INVALID" => {
            "That password isn't right. Telegram wants the one you chose for two-step verification."
        }
        "SRP_ID_INVALID" | "SRP_PASSWORD_CHANGED" => "The password changed a moment ago. Enter it once more.",
        "UPDATE_APP_TO_LOGIN" => "Telegram wants a newer version of HuangNotes for signing in. Look for an update.",
        "CHANNEL_PRIVATE" | "CHANNEL_INVALID" => {
            "The Telegram channel with your notes is gone. Connect Telegram again to start a new one."
        }
        "CHANNELS_TOO_MUCH" => {
            "Your Telegram account is in too many channels to add one for HuangNotes. Leave one you \
             don't need and try again."
        }
        "USER_RESTRICTED" => {
            "Telegram has limited this account, so it can't create the channel for your notes. \
             @SpamBot in Telegram tells you why."
        }
        _ if error.code == 420 => {
            return RemoteError::Wait(error.value.map_or(60, u64::from));
        }
        _ if error.code == 401 || error.name == "AUTH_KEY_DUPLICATED" => return signed_out(),
        _ if error.code >= 500 || error.code < 0 => return RemoteError::Offline("Telegram".into()),
        name => return RemoteError::Other(format!("Telegram refused a request ({name}).")),
    };
    RemoteError::Other(sentence.into())
}

#[cfg(test)]
mod tests {
    use grammers_tl_types as tl;

    use super::*;

    fn rpc(code: i32, message: &str) -> InvocationError {
        let error = tl::types::RpcError { error_code: code, error_message: message.into() };
        InvocationError::Rpc(error.into())
    }

    #[test]
    fn sorts_errors_by_what_the_user_can_do() {
        for (code, message) in [
            (401, "AUTH_KEY_UNREGISTERED"),
            (401, "SESSION_REVOKED"),
            (401, "SESSION_EXPIRED"),
            (401, "USER_DEACTIVATED"),
            (401, "USER_DEACTIVATED_BAN"),
            (406, "AUTH_KEY_DUPLICATED"),
        ] {
            let error = explain(rpc(code, message));
            assert!(matches!(error, RemoteError::SignedOut(_)), "{message}");
        }
        assert!(matches!(explain(rpc(420, "FLOOD_WAIT_321")), RemoteError::Wait(321)));
        assert!(matches!(explain(rpc(420, "FLOOD_PREMIUM_WAIT_7")), RemoteError::Wait(7)));
        for error in [
            rpc(500, "RPC_CALL_FAIL"),
            rpc(-503, "Timeout"),
            InvocationError::Io(std::io::ErrorKind::ConnectionReset.into()),
            InvocationError::Dropped("gone"),
        ] {
            assert!(matches!(explain(error), RemoteError::Offline(who) if who == "Telegram"));
        }
        let status = |status| transport::Error::BadStatus { status };
        let lost = [
            InvocationError::Transport(status(404)),
            InvocationError::Deserialize(DeserializeError::Transport(status(404))),
        ];
        for error in lost {
            assert!(unknown_key(&error));
            assert!(matches!(explain(error), RemoteError::SignedOut(_)));
        }
        let crowded = InvocationError::Deserialize(DeserializeError::Transport(status(429)));
        assert!(matches!(explain(crowded), RemoteError::Wait(60)));
    }

    #[test]
    fn has_a_sentence_for_every_mistake_in_signing_in() {
        for (message, word) in [
            ("API_ID_INVALID", "my.telegram.org"),
            ("CONNECTION_API_ID_INVALID", "my.telegram.org"),
            ("PHONE_NUMBER_INVALID", "country code"),
            ("PHONE_NUMBER_UNOCCUPIED", "no Telegram account"),
            ("PHONE_CODE_INVALID", "isn't right"),
            ("PHONE_CODE_EXPIRED", "expired"),
            ("PASSWORD_HASH_INVALID", "two-step"),
        ] {
            let text = explain(rpc(400, message)).to_string();
            assert!(text.contains(word) && !text.contains(message), "{text}");
        }
        assert!(explain(rpc(400, "SOMETHING_NEW")).to_string().contains("SOMETHING_NEW"));
        assert!(explain(rpc(500, "AUTH_RESTART")).to_string().contains("new code"));
    }
}
