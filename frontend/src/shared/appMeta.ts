/** Display identity for the desktop app (About/Help, window titles, HTML). */
export const APP_NAME = 'Dither Yuki';
export const APP_DEVELOPER = 'vasdas';
/** Wordmark + mark used next to Developer in Help (includes the name). */
export const APP_DEVELOPER_LOGO = '/icons/vasdas-icon.svg';
export const APP_TAGLINE =
  'A tile-based studio for dithering, palettes, and layered pixel-art images.';
export const APP_HOMEPAGE = 'https://github.com/edrdavid1/dith-yuki';
export const APP_COPYRIGHT = `Copyright © 2026 ${APP_DEVELOPER}`;

/**
 * On-disk project/pattern format shown in About/Help.
 * Independent of the app version; writers still emit the minimum minor needed.
 * App version comes from the Tauri package (`getVersion` / `CARGO_PKG_VERSION`).
 */
export const PROJECT_FORMAT_VERSION = '1.0';
