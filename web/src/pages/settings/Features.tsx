import { For, createSignal } from "solid-js";
import { api } from "../../api";
import { createLoad } from "../../load";
import { loadFeatures } from "../../session";
import { EmptyState } from "../../ui/EmptyState";
import { Skeleton } from "../../ui/Skeleton";
import { Switch } from "../../ui/Switch";
import { act } from "../../ui/submit";

export default function Features(props: { ws: string }) {
  const features = createLoad(
    () => props.ws,
    async (ws) => (await api.features(ws)).items,
  );
  const [saving, setSaving] = createSignal<string | undefined>(undefined);

  const flip = async (name: string, enabled: boolean) => {
    setSaving(name);
    await act({
      failed: "Couldn't change the feature",
      run: () => api.setFeature(props.ws, name, enabled),
    });
    features.reload();
    await loadFeatures(props.ws).catch(() => undefined);
    setSaving(undefined);
  };

  return (
    <div class="block">
      <h2>Features</h2>
      <p class="fine">
        Turn a module off to hide its pages and refuse its requests in this workspace. Its data
        stays.
      </p>
      {features.error() ? (
        <p class="error" role="alert">
          {features.error()}
        </p>
      ) : features.data() === undefined ? (
        <Skeleton lines={3} />
      ) : features.data()?.length === 0 ? (
        <EmptyState title="No modules to turn on or off">
          This server has no optional modules yet. Forms, feeds and scripts will appear here.
        </EmptyState>
      ) : (
        <ul class="setting-list">
          <For each={features.data()}>
            {(feature) => (
              <li class="setting-row">
                <div>
                  <div class="setting-name">{feature.name}</div>
                  <p class="fine">{feature.description}</p>
                </div>
                <Switch
                  label={feature.name}
                  checked={feature.enabled}
                  disabled={saving() !== undefined}
                  why="Saving another change"
                  onChange={(on) => void flip(feature.name, on)}
                />
              </li>
            )}
          </For>
        </ul>
      )}
    </div>
  );
}
