use gpui_kit::{AssetSource, Result, SharedString, assets::icon_assets};
use std::borrow::Cow;

use crate::art::{duck::PASSES, lab::Lab};

icon_assets!(
    Extra,
    [
        Clock,
        Cloud,
        CodeXml,
        Database,
        Download,
        File,
        FolderOpen,
        MessageSquare,
        Moon,
        Plug,
        SquarePen,
        SquareTerminal,
        Sun,
        Table,
        Trash
    ]
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, svg)) = Lab::TINTED
            .iter()
            .chain(PASSES)
            .find(|(name, _)| *name == path)
        {
            return Ok(Some(Cow::Borrowed(svg)));
        }
        match Extra.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(Extra.list(path)?);
        paths.extend(
            Lab::TINTED
                .iter()
                .chain(PASSES)
                .filter(|(name, _)| name.starts_with(path))
                .map(|(name, _)| SharedString::from(*name)),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
