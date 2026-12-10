// The server's JSON, typed by the schema generated from openapi.json (`mise run gen`).
import type { components, paths } from "./api/schema";

/** The error body every operation answers with: `{ error: { code, message, fields? } }`. */
type ErrorBody = { error?: { code?: string; message?: string; fields?: Record<string, string[]> } };

export class ApiFailure extends Error {
  constructor(
    readonly status: number,
    message: string,
    readonly code?: string,
    readonly fields?: Record<string, string[]>,
  ) {
    super(message);
  }
}

type Schemas = components["schemas"];
export type Me = Schemas["Me"];
export type Meta = Schemas["Meta"];
export type SignInMethods = Schemas["SignInMethods"];
export type MyWorkspace = Schemas["MyWorkspace"];
export type Project = Schemas["Project"];
export type Member = Schemas["Member"];
export type Invite = Schemas["Invite"];
export type InviteStatus = Schemas["InviteStatus"];
export type TokenView = Schemas["TokenView"];
export type SessionView = Schemas["SessionView"];
export type SecretInfo = Schemas["SecretInfo"];
export type Feature = Schemas["Feature"];
export type Role = Schemas["Role"];
export type Script = Schemas["Script"];
export type ScriptSummary = Schemas["ScriptSummary"];
export type ScriptRun = Schemas["ScriptRun"];
export type ScriptRunSummary = Schemas["ScriptRunSummary"];
export type RunStatus = Schemas["RunStatus"];
export type HookInfo = Schemas["ScriptsHookInfo"];
export type TestCase = Schemas["TestCase"];
export type CaseResult = Schemas["CaseResult"];
export type TestRun = Schemas["TestRun"];
export type Form = Schemas["Form"];
export type Submission = Schemas["Submission"];
export type SubmissionStatus = Schemas["SubmissionStatus"];
export type FieldDef = Schemas["FieldDef"];
export type FieldKind = Schemas["FieldKind"];
export type BotCheck = Schemas["BotCheck"];
export type TokenLevel = Schemas["TokenLevel"];
export type TokenExpiry = Schemas["TokenExpiry"];

type Method = "get" | "post" | "put" | "patch" | "delete";
type Path = keyof paths;
type MethodsOf<P extends Path> = {
  [M in Method]: NonNullable<paths[P][M]> extends never ? never : M;
}[Method];
type Op<P extends Path, M extends Method> = NonNullable<paths[P][M]>;

type Json<T> = T extends { content: { "application/json": infer B } } ? B : never;
type Reply<O> = O extends { responses: infer R }
  ? R extends { 200: infer S }
    ? Json<S>
    : R extends { 201: infer S }
      ? Json<S>
      : undefined
  : never;
type PathParams<O> = O extends { parameters: { path: infer P } }
  ? P extends Record<string, never>
    ? unknown
    : { path: P }
  : unknown;
type BodyOf<O> = O extends { requestBody: infer B }
  ? Json<NonNullable<B>> extends never
    ? unknown
    : { body: Json<NonNullable<B>> }
  : unknown;

type QueryOf<O> = O extends { parameters: { query: infer Q } }
  ? { query: Q }
  : O extends { parameters: { query?: infer Q } }
    ? [NonNullable<Q>] extends [never]
      ? unknown
      : { query?: NonNullable<Q> }
    : unknown;

/** What a call needs besides its method and path: the `{...}` params, the query and the JSON body, when the operation has them. */
export type Input<P extends Path, M extends Method> = PathParams<Op<P, M>> &
  QueryOf<Op<P, M>> &
  BodyOf<Op<P, M>>;
export type Output<P extends Path, M extends Method> = Reply<Op<P, M>>;

/** The path with each `{name}` replaced by its escaped value. A missing param throws: it is a bug, not a user error. */
export function fillPath(template: string, params: Record<string, string> = {}): string {
  return template.replace(/\{(\w+)\}/g, (_, name: string) => {
    const value = params[name];
    if (value === undefined) throw new Error(`missing path parameter ${name} for ${template}`);
    return encodeURIComponent(value);
  });
}

type Options = {
  path?: Record<string, string>;
  query?: Record<string, string | number | null | undefined>;
  body?: unknown;
  signal?: AbortSignal;
};

/** What every call may add: `signal` cancels the request, as for `fetch`. */
export type CallOptions = { signal?: AbortSignal };

/** `?a=1&b=2` from the params that have a value, or an empty string. */
export function queryString(query: Options["query"] = {}): string {
  const params = new URLSearchParams();
  for (const [name, value] of Object.entries(query)) {
    if (value !== undefined && value !== null) params.set(name, String(value));
  }
  const text = params.toString();
  return text ? `?${text}` : "";
}

/**
 * Calls an operation by method and path, as written in the schema: `call("get",
 * "/api/v1/workspaces/{workspace_id}/projects", { path: { workspace_id } })`. The params, the body and the
 * answer are typed from the schema, and a path or method the server doesn't have fails to compile.
 */
export async function call<P extends Path, M extends MethodsOf<P>>(
  method: M,
  path: P,
  ...[input]: keyof Input<P, M> extends never ? [CallOptions?] : [Input<P, M> & CallOptions]
): Promise<Output<P, M>> {
  const { path: params, query, body, signal } = (input ?? {}) as Options;
  const response = await fetch(fillPath(path, params) + queryString(query), {
    method: method.toUpperCase(),
    credentials: "same-origin",
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal,
  });
  if (!response.ok) throw await failure(response);
  if (response.status === 202 || response.status === 204) return undefined as Output<P, M>;
  return (await response.json()) as Output<P, M>;
}

async function failure(response: Response): Promise<ApiFailure> {
  if (response.status === 429) {
    const wait = response.headers.get("Retry-After");
    const when = wait ? `in ${waitWords(Number(wait))}` : "later";
    return new ApiFailure(429, `Too many tries. Try again ${when}.`, "rate_limited");
  }
  try {
    const { error } = (await response.json()) as ErrorBody;
    if (error?.message) {
      return new ApiFailure(response.status, failureMessage(error), error.code, error.fields);
    }
  } catch {
    // Not JSON: a proxy's page. The status says enough.
  }
  return new ApiFailure(response.status, `The server answered ${response.status}.`);
}

/** The server's message, with a field's own complaint when it gives one: "name: must be 1 to 120 characters". */
export function failureMessage(error: NonNullable<ErrorBody["error"]>): string {
  const fields = Object.entries(error.fields ?? {}).flatMap(([name, problems]) =>
    problems.map((problem) => `${name} ${problem}`),
  );
  return fields.length > 0 ? sentence(fields.join("; ")) : sentence(error.message ?? "");
}

function waitWords(secs: number): string {
  if (!Number.isFinite(secs) || secs <= 90) return `${Math.max(1, Math.round(secs || 1))} seconds`;
  return `${Math.ceil(secs / 60)} minutes`;
}

/** The server writes lowercase fragments; the page shows sentences. */
export function sentence(text: string): string {
  const first = text.charAt(0).toUpperCase() + text.slice(1);
  return /[.!?]$/.test(first) ? first : `${first}.`;
}

const V1 = "/api/v1";
const WS = `${V1}/workspaces/{workspace_id}` as const;
const FORMS = `${WS}/projects/{project_id}/forms` as const;
const SCRIPTS = `${WS}/projects/{project_id}/scripts` as const;

/** The operations the pages use, by name. Each is one typed `call`. */
export const api = {
  meta: () => call("get", `${V1}/meta`),
  me: () => call("get", `${V1}/me`),
  signOut: () => call("post", `${V1}/auth/sign-out`),
  sessions: () => call("get", `${V1}/me/sessions`),
  revokeSession: (session_id: string) =>
    call("delete", `${V1}/me/sessions/{session_id}`, { path: { session_id } }),

  workspaces: () => call("get", `${V1}/workspaces`),
  createWorkspace: (name: string) => call("post", `${V1}/workspaces`, { body: { name } }),
  renameWorkspace: (workspace_id: string, name: string) =>
    call("patch", `${WS}`, { path: { workspace_id }, body: { name } }),
  deleteWorkspace: (workspace_id: string) => call("delete", `${WS}`, { path: { workspace_id } }),
  leaveWorkspace: (workspace_id: string) => call("post", `${WS}/leave`, { path: { workspace_id } }),

  features: (workspace_id: string) => call("get", `${WS}/features`, { path: { workspace_id } }),
  setFeature: (workspace_id: string, name: string, enabled: boolean) =>
    call("put", `${WS}/features`, {
      path: { workspace_id },
      body: { features: [{ name, enabled }] },
    }),

  members: (workspace_id: string) => call("get", `${WS}/members`, { path: { workspace_id } }),
  setRole: (workspace_id: string, user_id: string, role: Role) =>
    call("patch", `${WS}/members/{user_id}`, { path: { workspace_id, user_id }, body: { role } }),
  removeMember: (workspace_id: string, user_id: string) =>
    call("delete", `${WS}/members/{user_id}`, { path: { workspace_id, user_id } }),

  invites: (workspace_id: string) => call("get", `${WS}/invites`, { path: { workspace_id } }),
  createInvite: (workspace_id: string, role: Role, max_uses: number) =>
    call("post", `${WS}/invites`, { path: { workspace_id }, body: { role, max_uses } }),
  revokeInvite: (workspace_id: string, invite_id: string) =>
    call("delete", `${WS}/invites/{invite_id}`, { path: { workspace_id, invite_id } }),
  previewInvite: (token: string) => call("post", `${V1}/invites/preview`, { body: { token } }),
  acceptInvite: (token: string) => call("post", `${V1}/invites/accept`, { body: { token } }),

  tokens: (workspace_id: string) => call("get", `${WS}/tokens`, { path: { workspace_id } }),
  createToken: (
    workspace_id: string,
    body: { name: string; level: TokenLevel; expires_in: TokenExpiry },
  ) => call("post", `${WS}/tokens`, { path: { workspace_id }, body }),
  revokeToken: (workspace_id: string, token_id: string) =>
    call("delete", `${WS}/tokens/{token_id}`, { path: { workspace_id, token_id } }),

  projects: (workspace_id: string) => call("get", `${WS}/projects`, { path: { workspace_id } }),
  createProject: (workspace_id: string, name: string) =>
    call("post", `${WS}/projects`, { path: { workspace_id }, body: { name } }),
  renameProject: (workspace_id: string, project_id: string, name: string) =>
    call("patch", `${WS}/projects/{project_id}`, {
      path: { workspace_id, project_id },
      body: { name },
    }),
  deleteProject: (workspace_id: string, project_id: string) =>
    call("delete", `${WS}/projects/{project_id}`, { path: { workspace_id, project_id } }),

  secrets: (workspace_id: string, project_id: string) =>
    call("get", `${WS}/projects/{project_id}/secrets`, { path: { workspace_id, project_id } }),
  putSecret: (workspace_id: string, project_id: string, name: string, value: string) =>
    call("put", `${WS}/projects/{project_id}/secrets/{name}`, {
      path: { workspace_id, project_id, name },
      body: { value },
    }),
  deleteSecret: (workspace_id: string, project_id: string, name: string) =>
    call("delete", `${WS}/projects/{project_id}/secrets/{name}`, {
      path: { workspace_id, project_id, name },
    }),

  hooks: (workspace_id: string, project_id: string, target_kind?: string) =>
    call("get", `${SCRIPTS}/hooks`, {
      path: { workspace_id, project_id },
      query: target_kind ? { target_kind } : {},
    }),
  scripts: (workspace_id: string, project_id: string, target_kind: string, target_id: string) =>
    call("get", `${SCRIPTS}`, {
      path: { workspace_id, project_id },
      query: { target_kind, target_id },
    }),
  script: (workspace_id: string, project_id: string, script_id: string) =>
    call("get", `${SCRIPTS}/{script_id}`, { path: { workspace_id, project_id, script_id } }),
  createScript: (
    workspace_id: string,
    project_id: string,
    body: {
      target_kind: string;
      target_id: string;
      hook: string;
      name: string;
      source: string;
      enabled?: boolean;
    },
  ) => call("post", `${SCRIPTS}`, { path: { workspace_id, project_id }, body }),
  updateScript: (
    workspace_id: string,
    project_id: string,
    script_id: string,
    body: { name?: string; source?: string; enabled?: boolean },
  ) =>
    call("patch", `${SCRIPTS}/{script_id}`, {
      path: { workspace_id, project_id, script_id },
      body,
    }),
  deleteScript: (workspace_id: string, project_id: string, script_id: string) =>
    call("delete", `${SCRIPTS}/{script_id}`, { path: { workspace_id, project_id, script_id } }),
  runs: (workspace_id: string, project_id: string, script_id: string) =>
    call("get", `${SCRIPTS}/{script_id}/runs`, { path: { workspace_id, project_id, script_id } }),
  run: (workspace_id: string, project_id: string, script_id: string, run_id: string) =>
    call("get", `${SCRIPTS}/{script_id}/runs/{run_id}`, {
      path: { workspace_id, project_id, script_id, run_id },
    }),

  tests: (workspace_id: string, project_id: string, script_id: string) =>
    call("get", `${SCRIPTS}/{script_id}/tests`, { path: { workspace_id, project_id, script_id } }),
  putTests: (workspace_id: string, project_id: string, script_id: string, cases: TestCase[]) =>
    call("put", `${SCRIPTS}/{script_id}/tests`, {
      path: { workspace_id, project_id, script_id },
      body: { cases },
    }),
  testScript: (
    workspace_id: string,
    project_id: string,
    body: { script_id?: string; hook?: string; source: string; cases: TestCase[] },
  ) => call("post", `${SCRIPTS}/test`, { path: { workspace_id, project_id }, body }),

  forms: (workspace_id: string, project_id: string) =>
    call("get", `${FORMS}`, { path: { workspace_id, project_id } }),
  form: (workspace_id: string, project_id: string, form_id: string) =>
    call("get", `${FORMS}/{form_id}`, { path: { workspace_id, project_id, form_id } }),
  createForm: (
    workspace_id: string,
    project_id: string,
    body: { name: string; redirect_url?: string; enabled?: boolean; fields?: FieldDef[] },
  ) => call("post", `${FORMS}`, { path: { workspace_id, project_id }, body }),
  updateForm: (
    workspace_id: string,
    project_id: string,
    form_id: string,
    body: {
      name?: string;
      redirect_url?: string;
      enabled?: boolean;
      fields?: FieldDef[];
      bot_check?: BotCheck;
      min_fill_ms?: number;
    },
  ) => call("patch", `${FORMS}/{form_id}`, { path: { workspace_id, project_id, form_id }, body }),
  deleteForm: (workspace_id: string, project_id: string, form_id: string) =>
    call("delete", `${FORMS}/{form_id}`, { path: { workspace_id, project_id, form_id } }),
  submissions: (
    workspace_id: string,
    project_id: string,
    form_id: string,
    status: SubmissionStatus,
    before?: string,
  ) =>
    call("get", `${FORMS}/{form_id}/submissions`, {
      path: { workspace_id, project_id, form_id },
      query: { before: before ?? null, status },
    }),
  setSubmissionStatus: (
    workspace_id: string,
    project_id: string,
    form_id: string,
    submission_id: string,
    status: SubmissionStatus,
  ) =>
    call("patch", `${FORMS}/{form_id}/submissions/{submission_id}`, {
      path: { workspace_id, project_id, form_id, submission_id },
      body: { status },
    }),
  deleteSubmission: (
    workspace_id: string,
    project_id: string,
    form_id: string,
    submission_id: string,
  ) =>
    call("delete", `${FORMS}/{form_id}/submissions/{submission_id}`, {
      path: { workspace_id, project_id, form_id, submission_id },
    }),
};
