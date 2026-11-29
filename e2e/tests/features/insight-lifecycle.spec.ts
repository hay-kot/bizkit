import { expect, test } from "../../fixtures/test";

test.use({ persona: "team" });

// Events take the time they arrive, so every person here is new this week;
// the Rust tests cover the other states with a fake clock.
test("build a lifecycle insight over any event and save it", async ({
  page,
  playwright,
  world,
  baseURL,
}) => {
  const workspace = world.workspaces.main!.id;
  const project = world.projects.site!.id;
  const base = `/api/v1/workspaces/${workspace}/analytics`;
  const api = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${world.api_keys.full!.token}` },
  });
  try {
    expect(
      (
        await api.post(`${base}/site`, { data: { project_id: project } })
      ).status(),
    ).toBe(201);
    const events = [
      { name: "signup", user_id: "ada" },
      { name: "project_opened", user_id: "bob" },
      { name: "project_opened", anon_id: "anon-cy" },
    ];
    expect(
      (
        await api.post(`${base}/events`, {
          data: { project_id: project, events },
        })
      ).status(),
    ).toBe(200);
    const hasEvents = async () => {
      const site = (await (
        await api.get(`${base}/site?project_id=${project}`)
      ).json()) as { has_events: boolean };
      return site.has_events;
    };
    await expect.poll(hasEvents).toBe(true);

    await page.goto(`/w/${workspace}/p/${project}/analytics/insights/new`);
    const builder = page.getByRole("region", { name: "Query builder" });
    const result = page.getByRole("region", { name: "Result" });

    await builder.getByRole("combobox", { name: "Measure" }).click();
    await page.getByRole("option", { name: /Lifecycle/ }).click();
    await expect(
      builder.getByRole("combobox", { name: "Event" }),
    ).toHaveAttribute("placeholder", "Any event");

    // Any event: all three people with a stored ID are new this week.
    await expect(result.getByText("Active users")).toBeVisible();
    await expect(result.getByText("3 new")).toBeVisible();
    await expect(
      result.getByRole("img", {
        name: /^New and Returning and Resurrected and Dormant from/,
      }),
    ).toBeVisible();
    const legend = result.getByRole("list", { name: "Series" });
    for (const state of ["New", "Returning", "Resurrected", "Dormant"]) {
      await expect(legend.getByRole("button", { name: state })).toBeVisible();
    }
    await expect(
      builder.getByRole("combobox", { name: "Breakdown" }),
    ).toBeHidden();
    await expect(
      builder.getByText("a lifecycle has no breakdown"),
    ).toBeVisible();

    await page.getByRole("button", { name: "Save insight" }).click();
    const save = page.getByRole("dialog", { name: "Save insight" });
    await save.getByLabel("Name").fill("Growth");
    await save.getByRole("button", { name: "Save insight" }).click();
    await expect(page.getByRole("heading", { name: "Growth" })).toBeVisible();

    const insights = (await (
      await api.get(`${base}/insights?project_id=${project}`)
    ).json()) as {
      items: { name: string; query: unknown }[];
    };
    expect(insights.items.find((i) => i.name === "Growth")?.query).toEqual({
      kind: "events",
      measure: "lifecycle",
    });
  } finally {
    await api.dispose();
  }
});
