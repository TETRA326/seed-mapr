import "leaflet/dist/leaflet.css";
import "./style.css";
import L from "leaflet";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { defaultIconSvg, offByDefault } from "./icons";

// ---------- types from the Rust side ----------
type PackInfo = { sources: string[]; dimensions: string[]; loader: string; warnings: string[]; notes: string[]; mods: number; millis: number };
type Biome = { id: string; color: string };
type StructEntry = { id: string; set: string; exact: boolean; density: number };
type WorldInfo = { generation: number; seed: string; dimension: string; biomes: Biome[]; structures: StructEntry[]; warnings: string[]; sea_level: number; millis: number };
type Found = { structure: string; exact: boolean; set: string; x: number; z: number };
type Instance = { name: string; launcher: string; path: string; mods: number };
type WorldSave = { folder: string; name: string; seed: string | null; version: string | null };

type Settings = {
  setupDone?: boolean;
  instancePath?: string | null;
  instanceName?: string;
  readSaves?: boolean;
  shade?: boolean;
  seed?: string;
  dimension?: string;
  world?: string;
  disabled?: string[]; // structure ids the user turned off
  enabled?: string[]; // ids turned on that are off by default
  colors?: Record<string, string>;
  enable3d?: boolean;
};

// ---------- state ----------
let settings: Settings = {};
let pack: PackInfo | null = null;
let world: WorldInfo | null = null;
let icons: Record<string, string> = {};
let iconDir = "";
let tileLayer: L.TileLayer | null = null;
const markers = L.layerGroup();
let currentTab = "structures";

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const isWindows = navigator.userAgent.includes("Windows");
const PROTO = isWindows ? "http://smap.localhost" : "smap://localhost";
const MAX_MARKERS = 2500;

function toast(msg: string, ms = 3500) {
  const t = $("toast");
  t.textContent = msg;
  t.classList.remove("hidden");
  clearTimeout((t as any)._h);
  (t as any)._h = setTimeout(() => t.classList.add("hidden"), ms);
}
function busy(on: boolean) {
  $("st-busy").classList.toggle("hidden", !on);
}
async function save() {
  await invoke("save_settings", { settings });
}
function prettyId(id: string) {
  const [ns, p] = id.includes(":") ? id.split(":") : ["minecraft", id];
  const name = (p.split("/").pop() ?? p).replace(/_/g, " ");
  return { ns, name: name.charAt(0).toUpperCase() + name.slice(1) };
}
const densityOf = new Map<string, number>();
function defaultOff(id: string) {
  if (offByDefault(id)) return true;
  const d = densityOf.get(id) ?? 0;
  return !id.startsWith("minecraft:") && d > 25; // very common modded structures
}
/** Hide common structures when zoomed far out so the map stays readable. */
function visibleAtZoom(id: string, z: number) {
  const d = densityOf.get(id) ?? 0;
  if (z <= -4) return d <= 3;
  if (z <= -3) return d <= 10;
  if (z <= -2) return d <= 30;
  return true;
}
function isEnabled(id: string) {
  if (defaultOff(id)) return (settings.enabled ?? []).includes(id);
  return !(settings.disabled ?? []).includes(id);
}
function setEnabled(id: string, on: boolean) {
  const dis = new Set(settings.disabled ?? []);
  const en = new Set(settings.enabled ?? []);
  if (defaultOff(id)) on ? en.add(id) : en.delete(id);
  else on ? dis.delete(id) : dis.add(id);
  settings.disabled = [...dis];
  settings.enabled = [...en];
}
function iconHtml(id: string, set?: string) {
  const custom = icons[id] ?? (set ? icons[set] : undefined);
  return custom ? `<img src="${custom}" alt="">` : defaultIconSvg(id);
}

// ---------- map ----------
// lng = block X, lat = block Z; zoom 0 = 1 block per pixel
const BlockCRS = L.extend({}, L.CRS.Simple, { transformation: new L.Transformation(1, 0, 1, 0) });
const map = L.map("map", {
  crs: BlockCRS,
  minZoom: -6,
  maxZoom: 4,
  zoomSnap: 1,
  center: [0, 0],
  zoom: -2,
  attributionControl: false,
  preferCanvas: false,
});
markers.addTo(map);

function tileUrl() {
  const shade = $<HTMLInputElement>("opt-shade").checked ? 1 : 0;
  const yl = $<HTMLInputElement>("opt-ylayer").checked ? `&y=${parseInt($<HTMLInputElement>("ylayer").value || "0")}` : "";
  return `${PROTO}/tile/${world!.generation}/{z}/{x}/{y}.png?shade=${shade}${yl}`;
}
function refreshTiles() {
  if (!world) return;
  if (tileLayer) tileLayer.remove();
  tileLayer = L.tileLayer(tileUrl(), { tileSize: 256, minZoom: -6, maxZoom: 4, minNativeZoom: -6, maxNativeZoom: 4, keepBuffer: 1, className: "tile-pixelated" });
  tileLayer.addTo(map);
}

let structTimer = 0;
let structReq = 0;
function scheduleStructures() {
  clearTimeout(structTimer);
  structTimer = window.setTimeout(loadStructures, 180);
}
async function loadStructures() {
  if (!world) return;
  const b = map.getBounds();
  const pad = 64;
  const minX = Math.floor(b.getWest()) - pad, maxX = Math.ceil(b.getEast()) + pad;
  // our CRS flips Y, so "north" is the larger Z
  const minZ = Math.floor(Math.min(b.getNorth(), b.getSouth())) - pad, maxZ = Math.ceil(Math.max(b.getNorth(), b.getSouth())) + pad;
  const z = map.getZoom();
  const only = world.structures.map((s) => s.id).filter((id) => isEnabled(id) && visibleAtZoom(id, z));
  const req = ++structReq;
  busy(true);
  try {
    const found = await invoke<Found[]>("structures_in", { minX, minZ, maxX, maxZ, only });
    if (req !== structReq) return;
    markers.clearLayers();
    const shown = found.slice(0, MAX_MARKERS);
    for (const f of shown) addMarker(f);
    $("st-count").textContent = found.length > MAX_MARKERS ? `${MAX_MARKERS}/${found.length} structures (zoom in)` : `${found.length} structures`;
  } catch (e) {
    console.error(e);
  } finally {
    if (req === structReq) busy(false);
  }
}
function addMarker(f: Found) {
  const icon = L.divIcon({ className: "smarker" + (f.exact ? "" : " approx"), html: iconHtml(f.structure, f.set), iconSize: [24, 24], iconAnchor: [12, 12] });
  const { ns, name } = prettyId(f.structure);
  const m = L.marker([f.z, f.x], { icon, keyboard: false });
  m.bindTooltip(`${name} <span style="color:#8b93a3">${f.x}, ${f.z}</span>`, { direction: "top", offset: [0, -10] });
  m.bindPopup(() => {
    const el = document.createElement("div");
    el.className = "popup";
    el.innerHTML = `<b>${name}</b><div class="mod">${ns} · ${f.structure}</div>
      <div class="xyz">X ${f.x} · Z ${f.z}</div>
      ${f.exact ? "" : `<div class="warn">Approximate: this mod places it with custom code.</div>`}
      <button data-a="tp">Copy /tp</button> <button data-a="xz">Copy X Z</button>`;
    el.querySelector('[data-a="tp"]')!.addEventListener("click", () => copy(`/tp @s ${f.x} ~ ${f.z}`));
    el.querySelector('[data-a="xz"]')!.addEventListener("click", () => copy(`${f.x} ${f.z}`));
    return el;
  });
  markers.addLayer(m);
}
async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast(`Copied: ${text}`, 1800);
  } catch {
    toast(text);
  }
}

let probeTimer = 0;
let lastMouse: L.LatLng | null = null;
map.on("mousemove", (e: L.LeafletMouseEvent) => {
  lastMouse = e.latlng;
  const x = Math.floor(e.latlng.lng), z = Math.floor(e.latlng.lat);
  $("st-pos").textContent = `X ${x}  Z ${z}`;
  if (!world || probeTimer) return;
  probeTimer = window.setTimeout(async () => {
    probeTimer = 0;
    if (!lastMouse || !world) return;
    const px = Math.floor(lastMouse.lng), pz = Math.floor(lastMouse.lat);
    try {
      const p = await invoke<{ biome: string; y: number }>("probe", { x: px, z: pz });
      const { name, ns } = prettyId(p.biome);
      $("st-biome").textContent = `${name}${ns !== "minecraft" ? ` (${ns})` : ""} · y≈${p.y}`;
    } catch {}
  }, 70);
});
map.on("contextmenu", (e: L.LeafletMouseEvent) => copy(`${Math.floor(e.latlng.lng)} ${Math.floor(e.latlng.lat)}`));
map.on("moveend zoomend", scheduleStructures);
map.on("zoomend", () => currentTab === "structures" && world && renderStructures());

// ---------- sidebar ----------
function fillDimensions() {
  const sel = $<HTMLSelectElement>("dimension");
  sel.innerHTML = "";
  for (const d of pack?.dimensions ?? []) {
    const o = document.createElement("option");
    o.value = d;
    o.textContent = prettyId(d).name + (d.startsWith("minecraft:") ? "" : ` (${prettyId(d).ns})`);
    sel.appendChild(o);
  }
  const want = settings.dimension ?? "minecraft:overworld";
  sel.value = (pack?.dimensions ?? []).includes(want) ? want : "minecraft:overworld";
}

type Row = { key: string; label: string; ids: string[]; exact: boolean; icon: string };
function structureRows(): Row[] {
  const bySet = new Map<string, StructEntry[]>();
  for (const s of world!.structures) {
    if (!bySet.has(s.set)) bySet.set(s.set, []);
    bySet.get(s.set)!.push(s);
  }
  const rows: Row[] = [];
  for (const [set, list] of bySet) {
    if (list.length >= 3) {
      rows.push({ key: set, label: `${prettyId(set).name} (${list.length} variants)`, ids: list.map((s) => s.id), exact: list.every((s) => s.exact), icon: icons[set] ? set : list[0].id });
    } else {
      for (const s of list) rows.push({ key: s.id, label: prettyId(s.id).name, ids: [s.id], exact: s.exact, icon: s.id });
    }
  }
  // a structure can appear in several sets; keep the first row for it
  const seen = new Set<string>();
  return rows
    .map((r) => ({ ...r, ids: r.ids.filter((i) => !seen.has(i) && (seen.add(i), true)) }))
    .filter((r) => r.ids.length)
    .sort((a, b) => a.label.localeCompare(b.label));
}

function renderStructures() {
  const pane = $("tab-structures");
  pane.innerHTML = "";
  if (!world) {
    pane.innerHTML = `<div class="meta">Load a map to see its structures.</div>`;
    return;
  }
  const q = $<HTMLInputElement>("filter").value.toLowerCase();
  const groups = new Map<string, Row[]>();
  for (const r of structureRows()) {
    if (q && !(r.key + " " + r.label + " " + r.ids.join(" ")).toLowerCase().includes(q)) continue;
    const ns = r.key.split(":")[0];
    if (!groups.has(ns)) groups.set(ns, []);
    groups.get(ns)!.push(r);
  }
  const order = [...groups.keys()].sort((a, b) => (a === "minecraft" ? -1 : b === "minecraft" ? 1 : a.localeCompare(b)));
  const z = map.getZoom();
  for (const ns of order) {
    const list = groups.get(ns)!;
    const g = document.createElement("div");
    g.className = "group";
    g.innerHTML = `<div class="group-head"><b>${ns}</b><button data-a="all">All</button><button data-a="none">None</button></div>`;
    const setAll = (on: boolean) => { list.forEach((r) => r.ids.forEach((i) => setEnabled(i, on))); save(); renderStructures(); loadStructures(); };
    g.querySelector('[data-a="all"]')!.addEventListener("click", () => setAll(true));
    g.querySelector('[data-a="none"]')!.addEventListener("click", () => setAll(false));
    for (const r of list) {
      const on = r.ids.some(isEnabled);
      const hidden = on && !r.ids.some((i) => visibleAtZoom(i, z));
      const row = document.createElement("label");
      row.className = "item";
      row.title = r.ids.join("\n") + (r.exact ? "" : "\nApproximate: custom mod placement/structure code");
      row.innerHTML = `<input type="checkbox" ${on ? "checked" : ""}>${iconHtml(r.icon)}<span class="name" ${hidden ? 'style="opacity:.55" title="Zoom in to see these"' : ""}>${r.label}</span>${r.exact ? "" : '<span class="approx" title="approximate">≈</span>'}<button class="ghost" title="Find nearest" style="padding:0 4px">⌖</button>`;
      const cb = row.querySelector("input")!;
      cb.addEventListener("change", () => { r.ids.forEach((i) => setEnabled(i, cb.checked)); save(); loadStructures(); });
      row.querySelector("button")!.addEventListener("click", (ev) => { ev.preventDefault(); locate(r.ids, r.label); });
      g.appendChild(row);
    }
    pane.appendChild(g);
  }
}

async function locate(ids: string[], label: string) {
  const c = map.getCenter();
  busy(true);
  try {
    const f = await invoke<Found | null>("locate", { ids, x: Math.floor(c.lng), z: Math.floor(c.lat), radius: 100000 });
    if (!f) return toast(`No ${label} found within 100k blocks`);
    if (!ids.some(isEnabled)) { ids.forEach((i) => setEnabled(i, true)); save(); renderStructures(); }
    map.setView([f.z, f.x], Math.max(map.getZoom(), -1));
    toast(`${prettyId(f.structure).name} at ${f.x}, ${f.z}`);
  } finally {
    busy(false);
  }
}

function renderBiomes() {
  const pane = $("tab-biomes");
  pane.innerHTML = "";
  if (!world) return;
  const q = $<HTMLInputElement>("filter").value.toLowerCase();
  const list = [...world.biomes].filter((b) => !q || b.id.includes(q)).sort((a, b) => a.id.localeCompare(b.id));
  for (const b of list) {
    const row = document.createElement("div");
    row.className = "item";
    const { ns, name } = prettyId(b.id);
    row.innerHTML = `<span class="swatch" style="background:${b.color}" title="Change colour"><input type="color" value="${b.color}"></span><span class="name">${name}</span><span class="meta">${ns === "minecraft" ? "" : ns}</span>`;
    row.querySelector("input")!.addEventListener("change", async (e) => {
      const v = (e.target as HTMLInputElement).value;
      settings.colors = { ...(settings.colors ?? {}), [b.id]: v };
      await save();
      await invoke("set_color_overrides", { overrides: settings.colors });
      await showMap(true);
    });
    pane.appendChild(row);
  }
}

function renderInfo() {
  const pane = $("tab-info");
  const lines: string[] = [];
  if (pack) {
    lines.push(`<h4>Data</h4>Loader: ${pack.loader} · ${pack.mods} mods · loaded in ${pack.millis} ms`);
    lines.push(`<h4>Worldgen sources (${pack.sources.length})</h4>` + pack.sources.join("\n"));
    if (pack.notes.length) lines.push(`<h4>Notes</h4>` + pack.notes.join("\n"));
    if (pack.warnings.length) lines.push(`<h4>Load warnings</h4>` + pack.warnings.join("\n"));
  }
  if (world) {
    lines.push(`<h4>World</h4>Seed ${world.seed} · ${world.dimension} · ${world.biomes.length} biomes · ${world.structures.length} structure types · built in ${world.millis} ms`);
    if (world.warnings.length) lines.push(`<h4>Generation notes</h4>` + world.warnings.join("\n"));
  }
  lines.push(`<h4>Custom icons</h4>Put PNG/SVG files in:\n${iconDir}\nnamed &lt;namespace&gt;/&lt;structure&gt;.png, e.g. cataclysm/acropolis.png`);
  pane.innerHTML = `<div class="info-list">${lines.join("\n")}</div>`;
}

function renderTab() {
  for (const t of ["structures", "biomes", "info"]) $(`tab-${t}`).classList.toggle("hidden", t !== currentTab);
  document.querySelectorAll<HTMLButtonElement>(".tab").forEach((b) => b.classList.toggle("active", b.dataset.tab === currentTab));
  $("filter").classList.toggle("hidden", currentTab === "info");
  if (currentTab === "structures") renderStructures();
  else if (currentTab === "biomes") renderBiomes();
  else renderInfo();
}

// ---------- loading ----------
async function loadPack() {
  busy(true);
  try {
    const path = settings.instancePath;
    pack = path ? await invoke<PackInfo>("load_instance", { path, world: settings.readSaves ? settings.world || null : null }) : await invoke<PackInfo>("load_vanilla");
    $("instance-name").textContent = settings.instanceName ?? (path ? path : "Vanilla");
    $("instance-meta").textContent = path ? `${pack.loader} · ${pack.mods} mods · ${pack.sources.length - 1} worldgen sources` : "No mods";
    fillDimensions();
    await refreshWorlds();
  } catch (e) {
    toast(`Could not load instance: ${e}`, 8000);
  } finally {
    busy(false);
  }
}

async function refreshWorlds() {
  const row = $("world-row");
  const sel = $<HTMLSelectElement>("world-select");
  if (!settings.readSaves || !settings.instancePath) {
    row.classList.add("hidden");
    return;
  }
  const worlds = await invoke<WorldSave[]>("list_worlds", { path: settings.instancePath });
  sel.innerHTML = `<option value="">Pick a world save…</option>`;
  for (const w of worlds) {
    const o = document.createElement("option");
    o.value = w.folder;
    o.textContent = `${w.name}${w.version ? ` (${w.version})` : ""}`;
    o.dataset.seed = w.seed ?? "";
    sel.appendChild(o);
  }
  sel.value = settings.world ?? "";
  row.classList.toggle("hidden", worlds.length === 0);
}

async function showMap(keepView = false) {
  if (!pack) await loadPack();
  if (!pack) return;
  const seed = $<HTMLInputElement>("seed").value.trim();
  if (!seed) return toast("Enter a seed first");
  const dimension = $<HTMLSelectElement>("dimension").value || "minecraft:overworld";
  busy(true);
  try {
    world = await invoke<WorldInfo>("open_world", { seed, dimension });
    densityOf.clear();
    for (const s of world.structures) densityOf.set(s.id, Math.max(densityOf.get(s.id) ?? 0, s.density));
    settings.seed = seed;
    settings.dimension = dimension;
    save();
    $("empty").classList.add("hidden");
    refreshTiles();
    if (!keepView) map.setView([0, 0], -2);
    renderTab();
    loadStructures();
    if (world.warnings.length) console.warn(world.warnings);
  } catch (e) {
    toast(`Could not build ${dimension}: ${e}`, 8000);
  } finally {
    busy(false);
  }
}

// ---------- setup wizard ----------
async function setupWizard(firstRun: boolean) {
  const modal = $("modal");
  const dlg = $("dialog");
  const found = await invoke<Instance[]>("detect_instances");
  let selected: string | null = settings.instancePath ?? null;
  let selectedName = settings.instanceName ?? "";
  const draw = () => {
    dlg.innerHTML = `
      <h2>${firstRun ? "Welcome to Seed Mapr" : "Setup"}</h2>
      <p>Pick the Minecraft instance whose mods and datapacks should shape the map.</p>
      <div class="list">
        <div class="inst ${selected === null ? "sel" : ""}" data-path=""><span class="n">Vanilla</span><span class="m">no mods</span></div>
        ${found.map((i) => `<div class="inst ${selected === i.path ? "sel" : ""}" data-path="${encodeURIComponent(i.path)}" data-name="${i.name}"><span class="n">${i.name}</span><span class="m">${i.launcher} · ${i.mods} mods</span></div>`).join("")}
        ${selected && !found.some((i) => i.path === selected) ? `<div class="inst sel" data-path="${encodeURIComponent(selected)}"><span class="n">${selectedName || selected}</span><span class="m">custom folder</span></div>` : ""}
      </div>
      <div class="row"><button id="wz-browse">Browse for a folder…</button><span class="meta">Pick the folder that contains <b>mods</b> (e.g. the instance's .minecraft)</span></div>
      <div class="opts">
        <label class="opt"><input id="wz-saves" type="checkbox" ${settings.readSaves ? "checked" : ""}><span>Read world saves<small>List this instance's worlds, fill in their seed and include their datapacks. Off by default.</small></span></label>
        <label class="opt"><input id="wz-shade" type="checkbox" ${settings.shade !== false ? "checked" : ""}><span>Hillshading<small>Shade the map by estimated terrain height.</small></span></label>
        <label class="opt"><input type="checkbox" disabled><span>3D terrain view<small>Coming in a later version.</small></span></label>
      </div>
      <div class="actions">${firstRun ? "" : '<button id="wz-cancel">Cancel</button>'}<button id="wz-ok" class="primary">Done</button></div>`;
    dlg.querySelectorAll<HTMLElement>(".inst").forEach((el) =>
      el.addEventListener("click", () => {
        const p = decodeURIComponent(el.dataset.path ?? "");
        selected = p || null;
        selectedName = el.dataset.name ?? "";
        draw();
      }),
    );
    dlg.querySelector("#wz-browse")!.addEventListener("click", async () => {
      const dir = await open({ directory: true, multiple: false, title: "Instance folder (contains mods)" });
      if (typeof dir === "string") {
        selected = dir;
        selectedName = dir.split(/[\\/]/).filter(Boolean).slice(-2).join("/");
        draw();
      }
    });
    dlg.querySelector("#wz-cancel")?.addEventListener("click", () => modal.classList.add("hidden"));
    dlg.querySelector("#wz-ok")!.addEventListener("click", async () => {
      const changed = selected !== (settings.instancePath ?? null) || (dlg.querySelector<HTMLInputElement>("#wz-saves")!.checked !== !!settings.readSaves);
      settings.instancePath = selected;
      settings.instanceName = selected ? selectedName || selected : "Vanilla";
      settings.readSaves = dlg.querySelector<HTMLInputElement>("#wz-saves")!.checked;
      settings.shade = dlg.querySelector<HTMLInputElement>("#wz-shade")!.checked;
      settings.setupDone = true;
      $<HTMLInputElement>("opt-shade").checked = settings.shade;
      await save();
      modal.classList.add("hidden");
      if (changed || !pack) {
        pack = null;
        world = null;
        await loadPack();
        if ($<HTMLInputElement>("seed").value.trim()) await showMap();
      } else refreshTiles();
    });
  };
  draw();
  modal.classList.remove("hidden");
}

// ---------- wiring ----------
function randomSeed() {
  const hi = Math.floor(Math.random() * 2 ** 31) * (Math.random() < 0.5 ? -1 : 1);
  const lo = Math.floor(Math.random() * 2 ** 32);
  return (BigInt(hi) * 4294967296n + BigInt(lo)).toString();
}

$("btn-go").addEventListener("click", () => showMap());
$("seed").addEventListener("keydown", (e) => { if ((e as KeyboardEvent).key === "Enter") showMap(); });
$("btn-random").addEventListener("click", () => { $<HTMLInputElement>("seed").value = randomSeed(); showMap(); });
$("btn-setup").addEventListener("click", () => setupWizard(false));
$("btn-instance").addEventListener("click", () => setupWizard(false));
$("dimension").addEventListener("change", () => world && showMap());
$("btn-goto").addEventListener("click", () => {
  const x = parseInt($<HTMLInputElement>("goto-x").value || "0"), z = parseInt($<HTMLInputElement>("goto-z").value || "0");
  map.setView([z, x], Math.max(map.getZoom(), 0));
});
$("opt-shade").addEventListener("change", () => { settings.shade = $<HTMLInputElement>("opt-shade").checked; save(); refreshTiles(); });
$("opt-ylayer").addEventListener("change", () => { $("ylayer").classList.toggle("hidden", !$<HTMLInputElement>("opt-ylayer").checked); refreshTiles(); });
$("ylayer").addEventListener("change", refreshTiles);
$("world-select").addEventListener("change", async () => {
  const sel = $<HTMLSelectElement>("world-select");
  settings.world = sel.value;
  const seed = sel.selectedOptions[0]?.dataset.seed;
  if (seed) $<HTMLInputElement>("seed").value = seed;
  await save();
  await loadPack(); // world datapacks
  if (seed) await showMap();
});
$("filter").addEventListener("input", () => renderTab());
document.querySelectorAll<HTMLButtonElement>(".tab").forEach((b) => b.addEventListener("click", () => { currentTab = b.dataset.tab!; renderTab(); }));

async function init() {
  settings = await invoke<Settings>("get_settings");
  [iconDir, icons] = await invoke<[string, Record<string, string>]>("load_icons");
  if (settings.colors) await invoke("set_color_overrides", { overrides: settings.colors });
  $<HTMLInputElement>("seed").value = settings.seed ?? "";
  $<HTMLInputElement>("opt-shade").checked = settings.shade !== false;
  renderTab();
  if (!settings.setupDone) {
    await setupWizard(true);
    return;
  }
  await loadPack();
  if (settings.seed) await showMap();
}
init();
