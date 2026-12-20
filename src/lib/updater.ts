import { open } from '@tauri-apps/plugin-shell';
import { message } from '@tauri-apps/plugin-dialog';
import { isTauri } from '$api/tauri';

const releases = 'https://github.com/gh0stinthemirr0r/GhostOps/releases/latest';

export async function openReleases() {
  if (!isTauri()) {
    window.open(releases, '_blank', 'noopener,noreferrer');
    return;
  }
  try {
    await open(releases);
  } catch {
    await message(`Open this page in your browser to download GhostOps updates:\n${releases}`, {
      title: 'GhostOps releases'
    });
  }
}
