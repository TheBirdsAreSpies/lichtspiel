// The plugins that show something to people (GET /api/plugins/panels): `settings` ones under Settings →
// Account, `sidebar` ones as a page of their own in the left menu. Asked for after signing in, and again
// when the owner switches a plugin on or off.
import { reactive, ref } from 'vue';
import { get, session } from './api';

export interface PanelInfo { id: string, name: string, settings?: boolean, sidebar?: boolean }
export const panels = reactive({ list: [] as PanelInfo[], loaded: false });
export async function loadPanels() {
  try { panels.list = (await get<{ panels: PanelInfo[] }>('/api/plugins/panels')).panels; } catch { panels.list = []; }
  panels.loaded = true;
}

// ---- the settings' search finds plugins too (owner), by name, id and description
export interface Installed { id: string, name: string, description?: string, enabled: boolean, user_panel?: boolean, placement?: string }
const installed = ref<Installed[]>([]);
let asked = 0;
export function pluginMatches(query: string): Installed[] {
  const q = query.trim().toLowerCase();
  if (!q || !session.me || !session.me.admin) return [];
  // (The list is read when a search starts, again after a minute; the answer draws the results again.)
  if (Date.now() - asked > 60000) {
    asked = Date.now();
    get<{ plugins: Installed[] }>('/api/plugins').then(r => { installed.value = r.plugins; }).catch(() => { asked = 0; });
  }
  return installed.value.filter(p => [p.name, p.id, p.description].some(s => (s || '').toLowerCase().includes(q)));
}
