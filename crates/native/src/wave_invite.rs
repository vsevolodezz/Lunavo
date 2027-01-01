//! Yandex Music web v4.1880.2: the Collection create action unwraps the
//! created room's ID and formats its HTTPS /multivibe/:roomId invitation.
//! This is not the personal /myvibe share route or a collection landing page.

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum CopyNotice {
    Copied,
    ClipboardUnavailable,
    MissingInvite,
}

impl CopyNotice {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Copied => "Ссылка-приглашение скопирована",
            Self::ClipboardUnavailable => "Приглашение готово, но не удалось скопировать ссылку",
            Self::MissingInvite => "Не удалось получить ссылку-приглашение",
        }
    }
}

pub(crate) fn copy_created_invite(id: &str, write: impl FnOnce(String) -> bool) -> CopyNotice {
    let Some(url) = ym_api::client::experiments_wave::invite::room_invite_url(id) else {
        return CopyNotice::MissingInvite;
    };
    if write(url) {
        CopyNotice::Copied
    } else {
        CopyNotice::ClipboardUnavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_invite_and_native_clipboard_feedback() {
        let id = "room-19_ABC.4~x";
        let written = std::cell::RefCell::new(Vec::new());
        for (ok, expected) in [(true, CopyNotice::Copied),
            (false, CopyNotice::ClipboardUnavailable)] {
            assert_eq!(copy_created_invite(id, |url| { written.borrow_mut().push(url); ok }), expected);
        }
        assert_eq!(*written.borrow(), ["https://music.yandex.ru/multivibe/room-19_ABC.4~x"; 2]);
        assert_eq!(copy_created_invite(&"a".repeat(1024), |_| true), CopyNotice::Copied);
    }

    #[test]
    fn invalid_or_ambiguous_identifier_preserves_clipboard() {
        for id in ["", ".", "..", "x y", "x\r\n", &"x".repeat(1025)] {
            assert_eq!(copy_created_invite(id, |_| panic!("unexpected write")), CopyNotice::MissingInvite);
        }
    }
}
