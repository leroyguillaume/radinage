import {
	ActionIcon,
	Alert,
	Box,
	Button,
	Code,
	CopyButton,
	Group,
	Paper,
	Stack,
	Tabs,
	Text,
	Title,
	Tooltip,
} from "@mantine/core";
import {
	IconCheck,
	IconCopy,
	IconEye,
	IconKey,
	IconMessage,
} from "@tabler/icons-react";
import { createFileRoute, Link, Navigate } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { isExpired } from "@/components/AccessTokensSection";
import { PageHeader } from "@/components/PageHeader";
import { useAccessTokens, useBelowBreakpoint, useFeatures } from "@/lib/hooks";
import { palette } from "@/theme";

export const Route = createFileRoute("/mcp")({
	component: McpRoute,
});

function CopyIcon({ value }: { value: string }) {
	const { t } = useTranslation();
	return (
		<CopyButton value={value}>
			{({ copied, copy }) => (
				<Tooltip label={copied ? t("mcp.copied") : t("mcp.copy")}>
					<ActionIcon
						variant="subtle"
						color={copied ? "forest" : "gray"}
						size={44}
						onClick={copy}
						aria-label={t("mcp.copy")}
					>
						{copied ? <IconCheck size={18} /> : <IconCopy size={18} />}
					</ActionIcon>
				</Tooltip>
			)}
		</CopyButton>
	);
}

function Snippet({ code }: { code: string }) {
	return (
		<Box pos="relative">
			<Code
				block
				bg={palette.text}
				c="leaf.1"
				fz={13}
				p="md"
				pr={56}
				style={{ borderRadius: 14 }}
			>
				{code}
			</Code>
			<Box pos="absolute" top={4} right={4} c="forest.2">
				<CopyIcon value={code} />
			</Box>
		</Box>
	);
}

function Step({
	number,
	title,
	children,
}: {
	number: number;
	title: string;
	children: ReactNode;
}) {
	return (
		<Paper>
			<Group align="flex-start" wrap="nowrap" gap="md">
				<Box
					w={32}
					h={32}
					bg="leaf.1"
					c="forest.8"
					fw={800}
					className="flex flex-none items-center justify-center rounded-full"
				>
					{number}
				</Box>
				<Stack gap="sm" className="min-w-0 flex-1">
					<Title order={3} fz={20}>
						{title}
					</Title>
					{children}
				</Stack>
			</Group>
		</Paper>
	);
}

/** The commands and settings a client needs, the token left for the user to paste. */
export function clientSnippets(url: string, token: string) {
	return {
		claudeCode: [
			"claude mcp add --transport http radinage \\",
			`  ${url} \\`,
			`  --header "Authorization: Bearer ${token}"`,
		].join("\n"),
		claudeDesktop: JSON.stringify(
			{
				mcpServers: {
					radinage: {
						command: "npx",
						// biome-ignore lint/suspicious/noTemplateCurlyInString: mcp-remote expands ${AUTH} from env; the space in "Bearer …" breaks its args on Windows otherwise.
						args: ["mcp-remote", url, "--header", "Authorization:${AUTH}"],
						env: { AUTH: `Bearer ${token}` },
					},
				},
			},
			null,
			2,
		),
	};
}

function McpPage({ url }: { url: string }) {
	const { t } = useTranslation();
	const tokensQuery = useAccessTokens();
	const now = new Date();
	const active = (tokensQuery.data ?? []).filter(
		(token) => !isExpired(token, now),
	).length;
	const placeholder = t("mcp.tokenPlaceholder");
	const snippets = clientSnippets(url, placeholder);
	const examples = ["groceries", "budgets", "categories"] as const;

	return (
		<div className="h-full overflow-auto">
			<Stack
				maw={720}
				mx="auto"
				px={{ base: "md", sm: "lg" }}
				py={{ base: "md", sm: "xl" }}
				gap="lg"
			>
				<PageHeader title={t("mcp.title")} subtitle={t("mcp.subtitle")} />

				<Paper>
					<Stack gap="xs">
						<Text size="sm" fw={600}>
							{t("mcp.serverUrl")}
						</Text>
						<Group
							wrap="nowrap"
							gap="xs"
							pl="sm"
							bg={palette.surfaceMuted}
							style={{
								border: `1px solid ${palette.border}`,
								borderRadius: 14,
							}}
						>
							<Code
								bg="transparent"
								fz="sm"
								className="min-w-0 flex-1 truncate"
							>
								{url}
							</Code>
							<CopyIcon value={url} />
						</Group>
					</Stack>
				</Paper>

				<Step number={1} title={t("mcp.tokenStep")}>
					{tokensQuery.isSuccess && (
						<Text size="sm" c="dimmed">
							{active === 0
								? t("mcp.noActiveTokens")
								: t("mcp.activeTokens", { count: active })}
						</Text>
					)}
					<Box>
						<Button
							component={Link}
							to="/settings"
							variant="default"
							leftSection={<IconKey size={18} />}
						>
							{t("mcp.manageTokens")}
						</Button>
					</Box>
				</Step>

				<Step number={2} title={t("mcp.clientStep")}>
					<Tabs defaultValue="claudeCode">
						<Tabs.List>
							<Tabs.Tab value="claudeCode">
								{t("mcp.clients.claudeCode")}
							</Tabs.Tab>
							<Tabs.Tab value="claudeDesktop">
								{t("mcp.clients.claudeDesktop")}
							</Tabs.Tab>
							<Tabs.Tab value="other">{t("mcp.clients.other")}</Tabs.Tab>
						</Tabs.List>
						<Tabs.Panel value="claudeCode" pt="md">
							<Snippet code={snippets.claudeCode} />
						</Tabs.Panel>
						<Tabs.Panel value="claudeDesktop" pt="md">
							<Stack gap="xs">
								<Text size="sm" c="dimmed">
									{t("mcp.desktopHint")}
								</Text>
								<Snippet code={snippets.claudeDesktop} />
							</Stack>
						</Tabs.Panel>
						<Tabs.Panel value="other" pt="md">
							<Box
								component="dl"
								m={0}
								className="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-4 gap-y-2"
							>
								<Text component="dt" size="sm" fw={600} c="dimmed">
									{t("mcp.transport")}
								</Text>
								<Code component="dd" m={0} bg="transparent">
									Streamable HTTP
								</Code>
								<Text component="dt" size="sm" fw={600} c="dimmed">
									{t("mcp.url")}
								</Text>
								<Code
									component="dd"
									m={0}
									bg="transparent"
									className="[overflow-wrap:anywhere]"
								>
									{url}
								</Code>
								<Text component="dt" size="sm" fw={600} c="dimmed">
									{t("mcp.header")}
								</Text>
								<Code
									component="dd"
									m={0}
									bg="transparent"
									className="[overflow-wrap:anywhere]"
								>
									{`Authorization: Bearer ${placeholder}`}
								</Code>
							</Box>
						</Tabs.Panel>
					</Tabs>
				</Step>

				<Step number={3} title={t("mcp.askStep")}>
					<Stack gap="xs">
						{examples.map((example) => (
							<Group
								key={example}
								wrap="nowrap"
								gap="sm"
								px="md"
								py="sm"
								bg={palette.surfaceMuted}
								style={{
									border: `1px solid ${palette.border}`,
									borderRadius: 14,
								}}
							>
								<Box c="forest.6" className="flex flex-none">
									<IconMessage size={18} />
								</Box>
								<Text size="sm">{t(`mcp.examples.${example}`)}</Text>
							</Group>
						))}
					</Stack>
				</Step>

				<Alert color="gray" icon={<IconEye size={16} />}>
					{t("mcp.footer")}
				</Alert>
			</Stack>
		</div>
	);
}

/** Desktop only, and only when the deployment enables MCP: anywhere else, the summary. */
export function McpRoute() {
	const isMobile = useBelowBreakpoint("sm");
	const features = useFeatures();
	if (features.isPending) {
		return null;
	}
	const url = features.data?.mcp?.url;
	if (isMobile || url === undefined) {
		return <Navigate to="/" replace />;
	}
	return <McpPage url={url} />;
}
