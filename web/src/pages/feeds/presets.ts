import type { components } from "../../api/schema";

export type Preset = components["schemas"]["Preset"];

export type PresetInfo = {
  preset: Preset;
  label: string;
  /** The name a project secret for this provider usually has. Its first word finds a fitting secret. */
  secretName: string;
  /** The headers the provider sends. */
  sends: string;
  /** Where the secret the provider signs with comes from. */
  secretFrom: string;
  /** What the project secret holds, when it is not "the signing secret". */
  holds?: string;
};

/**
 * The providers the server knows, in the order the picker shows them. The server has no op that lists presets,
 * so the labels and help live here; the `Preset` type keeps the list in step with the schema.
 */
export const PRESETS: PresetInfo[] = [
  {
    preset: "github",
    secretName: "GITHUB_WEBHOOK_SECRET",
    label: "GitHub",
    sends: "X-Hub-Signature-256",
    secretFrom:
      "the Secret field of the GitHub webhook. Set the content type to application/json there.",
  },
  {
    preset: "shopify",
    secretName: "SHOPIFY_WEBHOOK_SECRET",
    label: "Shopify",
    sends: "X-Shopify-Hmac-Sha256",
    secretFrom:
      "the app's client secret, or the signing key on the Notifications page for a webhook made in the admin.",
  },
  {
    preset: "linear",
    secretName: "LINEAR_WEBHOOK_SECRET",
    label: "Linear",
    sends: "Linear-Signature",
    secretFrom: "the signing secret Linear shows when you create the webhook.",
  },
  {
    preset: "sentry",
    secretName: "SENTRY_CLIENT_SECRET",
    label: "Sentry",
    sends: "Sentry-Hook-Signature",
    secretFrom: "the client secret of the Sentry integration.",
  },
  {
    preset: "stripe",
    secretName: "STRIPE_WEBHOOK_SECRET",
    label: "Stripe",
    sends: "Stripe-Signature",
    secretFrom: "the signing secret of the webhook endpoint in Stripe. It starts with whsec_.",
  },
  {
    preset: "slack",
    secretName: "SLACK_SIGNING_SECRET",
    label: "Slack",
    sends: "X-Slack-Signature and X-Slack-Request-Timestamp",
    secretFrom: "the signing secret on the Basic Information page of the Slack app.",
  },
  {
    preset: "standard_webhooks",
    secretName: "STANDARD_WEBHOOKS_SECRET",
    label: "Standard Webhooks",
    sends: "webhook-id, webhook-timestamp and webhook-signature",
    secretFrom: "the endpoint's signing secret: whsec_ followed by base64.",
  },
  {
    preset: "gitlab_token",
    secretName: "GITLAB_WEBHOOK_TOKEN",
    label: "GitLab secret token",
    sends: "X-Gitlab-Token",
    secretFrom: "the Secret token field of the GitLab webhook.",
  },
  {
    preset: "gitlab_signing",
    secretName: "GITLAB_SIGNING_TOKEN",
    label: "GitLab signing token",
    sends: "webhook-id, webhook-timestamp and webhook-signature",
    secretFrom: "the signing token GitLab shows for the webhook (GitLab 19.0 and later).",
  },
  {
    preset: "discord",
    secretName: "DISCORD_PUBLIC_KEY",
    label: "Discord",
    sends: "X-Signature-Ed25519 and X-Signature-Timestamp",
    secretFrom: "the application's public key on the General Information page.",
    holds: "the public key",
  },
];

export function presetInfo(preset: string | null | undefined): PresetInfo | undefined {
  return PRESETS.find((p) => p.preset === preset);
}

/** The provider's setup advice, as one or two sentences. */
export function presetHint(info: PresetInfo): string {
  const holds = info.holds ?? "the signing secret";
  return `${info.label} sends ${info.sends}. The project secret holds ${holds}: ${info.secretFrom}`;
}
