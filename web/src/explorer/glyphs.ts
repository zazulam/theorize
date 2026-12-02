// Family glyphs (product design §9.5).

export function FAMILY_GLYPH(type: string): string {
  const t = type.toLowerCase();
  if (t.includes("field")) return "⌁";
  if (t.includes("surface") || t === "realfunction") return "⛰";
  if (t.includes("curve")) return "◯";
  if (t.includes("matrix") || t.includes("linear") || t.includes("tensor")) return "▦";
  if (t.includes("group") || t.includes("perm") || t.includes("element")) return "✳";
  if (t.includes("ring") || t.includes("field") || t.includes("zmod")) return "◇";
  if (t.includes("model")) return "⧉";
  if (t.includes("complex")) return "ℂ";
  if (t.includes("map")) return "↻";
  if (t.includes("vector")) return "→";
  return "·";
}
