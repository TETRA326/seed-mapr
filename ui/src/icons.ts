// Default structure icons, chosen by keywords in the structure id.
// Custom icons (from the icons folder) always win over these.

type Glyph = { keys: string[]; color: string; path: string };

// 24x24 glyphs, drawn in white on a coloured disc.
const G = {
  house: "M12 5 5 11h2v7h4v-4h2v4h4v-7h2z",
  pyramid: "M12 5 4 18h16z M12 9l-4 7h8z",
  skull: "M12 5a6 6 0 0 0-6 6c0 2 1 3 2 4v3h2v-2h1v2h2v-2h1v2h2v-3c1-1 2-2 2-4a6 6 0 0 0-6-6zm-2.5 5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z",
  eye: "M12 7c-4 0-7 5-7 5s3 5 7 5 7-5 7-5-3-5-7-5zm0 2.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z",
  trident: "M11 5h2v3h2V5h2v5h-4v9h-2v-9H7V5h2v3h2z",
  column: "M8 6h8v2h-1v6l1 1v3H8v-3l1-1V8H8z M10 9v5h1V9z",
  portal: "M7 4h10v16H7z M9 6v12h6V6z",
  ship: "M5 14h14l-2 4H7z M11 5h1l5 8h-6z M10 8v5H7z",
  pick: "M5 9c3-3 9-4 14 0-3-1-5-1-6 0l-6 9-2-1 6-8c-2-1-4-1-6 0z",
  castle: "M5 9h2V7h2v2h2V7h2v2h2V7h2v2h2v10h-5v-4h-4v4H5z",
  tower: "M9 4h6v3h-1v11h2v2H8v-2h2V7H9z",
  chest: "M5 9h14v9H5z M5 6h14v3H5z M11 10h2v3h-2z",
  dome: "M5 17a7 7 0 0 1 14 0z M10 17v-3h4v3z",
  crown: "M5 17h14v2H5z M5 8l4 4 3-6 3 6 4-4-1 8H6z",
  hex: "M12 4l7 4v8l-7 4-7-4V8z M12 8l-3.5 2v4L12 16l3.5-2v-4z",
  tent: "M12 5 4 18h16z M12 11l-3 7h6z",
  tree: "M12 4l5 7h-3l4 5h-5v3h-2v-3H6l4-5H7z",
  rock: "M6 16l2-6 4-2 4 2 2 6z",
  star: "M12 4l2.4 5 5.6.6-4.2 3.8 1.2 5.6L12 16.3 7 19l1.2-5.6L4 9.6 9.6 9z",
  well: "M7 9h10v2H7z M8 11h8v7H8z M9 6h6l1 3H8z",
  orb: "M12 6a6 6 0 1 1 0 12 6 6 0 0 1 0-12zm0 3a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
};

const GLYPHS: Glyph[] = [
  { keys: ["stronghold"], color: "#4b3a7a", path: G.eye },
  { keys: ["village", "town", "settlement", "hamlet"], color: "#b07a2e", path: G.house },
  { keys: ["monument", "sunken", "atlantis"], color: "#1f6f8b", path: G.trident },
  { keys: ["mansion", "manor", "castle", "keep", "citadel", "fortress", "bastion", "fort"], color: "#6b4a3a", path: G.castle },
  { keys: ["pyramid", "temple", "ziggurat"], color: "#c08a2a", path: G.pyramid },
  { keys: ["dungeon", "crypt", "catacomb", "tomb", "grave", "lair", "prison"], color: "#6a2f2f", path: G.skull },
  { keys: ["arena", "boss", "acropolis", "throne", "chamber", "factory", "blossom"], color: "#9a2f6a", path: G.crown },
  { keys: ["ancient_city", "city"], color: "#1f3a4a", path: G.castle },
  { keys: ["portal", "gate", "rift"], color: "#5b2f8a", path: G.portal },
  { keys: ["shipwreck", "ship", "boat", "flotsam", "raft"], color: "#355f8a", path: G.ship },
  { keys: ["mineshaft", "mine", "quarry", "refinery"], color: "#5a5a5a", path: G.pick },
  { keys: ["outpost", "tower", "watch", "lighthouse", "spire", "obelisk"], color: "#4a5a6a", path: G.tower },
  { keys: ["treasure", "loot", "vault", "cache"], color: "#a8902a", path: G.chest },
  { keys: ["igloo", "dome", "observatory"], color: "#6a8aa8", path: G.dome },
  { keys: ["camp", "tent"], color: "#7a5a2a", path: G.tent },
  { keys: ["ruin", "trail", "remains", "rubble", "abandoned"], color: "#7a6a52", path: G.column },
  { keys: ["nest", "hive", "geode", "amethyst"], color: "#8a5fb0", path: G.hex },
  { keys: ["camp", "tent"], color: "#7a5a2a", path: G.tent },
  { keys: ["hut", "cabin", "house", "shack", "cottage", "home"], color: "#8a6a3a", path: G.house },
  { keys: ["well", "oasis", "fountain"], color: "#2a7a8a", path: G.well },
  { keys: ["tree", "bush", "log", "stump", "grove", "garden"], color: "#3a6a2a", path: G.tree },
  { keys: ["rock", "boulder", "pile", "pillar", "fossil", "skull", "bone"], color: "#5f5f55", path: G.rock },
  { keys: ["end_city", "end"], color: "#7a6aa8", path: G.tower },
  { keys: ["meteor", "crystal", "star"], color: "#a85f2a", path: G.star },
];

const cache = new Map<string, string>();

export function defaultIconSvg(id: string): string {
  const hit = cache.get(id);
  if (hit) return hit;
  const path = id.split(":")[1] ?? id;
  const g = GLYPHS.find((g) => g.keys.some((k) => path.includes(k)));
  let color = g?.color;
  if (!color) {
    let h = 0;
    for (const c of id) h = (h * 31 + c.charCodeAt(0)) | 0;
    color = `hsl(${Math.abs(h) % 360} 45% 38%)`;
  }
  const glyph = g?.path ?? G.orb;
  const svg = `<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="11" fill="${color}" stroke="#0b0d11" stroke-width="1.5"/><path d="${glyph}" fill="#fff" fill-rule="evenodd" transform="translate(2.4 2.4) scale(.8)"/></svg>`;
  cache.set(id, svg);
  return svg;
}

/** Small decorative structures that are off by default (there are thousands of them). */
export function offByDefault(id: string): boolean {
  const p = id.split(":")[1] ?? id;
  if (/(^|[_/])(rock|rocks|bush|log|logs|tree|trees|pile|skull|totem|boulder|stump|fallen|flower|grass|snow_pile|spruce_log|bundle)([_/]|\d|$)/.test(p)) return true;
  if (p === "mineshaft" || p === "mineshaft_mesa" || p.startsWith("mineshaft_")) return true;
  if (id.startsWith("additionalstructures:") && /(dead_tree|rock|bush|log|pile)/.test(p)) return true;
  return false;
}
