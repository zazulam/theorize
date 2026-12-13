// "… needs the Lean add-on · Add": shown wherever an add-on would help, with a button
// that adds it on the spot (adding Lean's first part downloads nothing).

import { useEffect } from "react";
import { addAddon, addonName, isAdded, refreshAddons, useAddons } from "./addons";

export function AddonNotice({ ids, what }: { ids: string[]; what: string }) {
  const addons = useAddons((s) => s.addons);
  const loaded = useAddons((s) => s.loaded);
  useEffect(() => {
    if (!loaded) void refreshAddons().catch(() => undefined);
  }, [loaded]);
  // Only add-ons this version knows about, and that aren't here yet.
  const missing = [...new Set(ids)].filter((id) => loaded && addons.some((a) => a.id === id) && !isAdded(addons, id));
  if (missing.length === 0) return null;
  return (
    <>
      {missing.map((id) => (
        <p key={id} className="small addon-notice" role="note">
          <span>
            {what} wants the {addonName(addons, id)} add-on.
          </span>
          <button type="button" className="btn ghost" onClick={() => void addAddon(id)}>
            Add
          </button>
        </p>
      ))}
    </>
  );
}
