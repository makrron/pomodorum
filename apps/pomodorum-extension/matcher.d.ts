export interface WebsiteRuleSpec {
  host: string;
  path_prefix?: string | null;
  allow?: boolean;
}

export interface ExtensionStateLike {
  active?: boolean;
  rules?: WebsiteRuleSpec[];
}

export function trimTrailingChar(value: string, char: string): string;

export function parsePairUri(
  raw: string,
): { port: number; token: string } | null;

export function normalizeHost(pattern: string): string | null;

export function evaluateUrl(
  urlString: string,
  state: ExtensionStateLike | null | undefined,
): {
  blocked: boolean;
  matchedRule: WebsiteRuleSpec | null;
  host: string | null;
};

export function formatRemaining(ms: number): string;

export function formatRuleLabel(
  rule: WebsiteRuleSpec | null | undefined,
): string;
