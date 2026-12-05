import {
	ActionIcon,
	Alert,
	Anchor,
	Badge,
	Box,
	Button,
	Checkbox,
	Code,
	CopyButton,
	Group,
	Loader,
	Modal,
	Paper,
	SegmentedControl,
	Stack,
	Text,
	TextInput,
	Title,
	Tooltip,
} from "@mantine/core";
import { DateInput } from "@mantine/dates";
import {
	IconAlertCircle,
	IconCheck,
	IconCopy,
	IconPlugConnected,
	IconPlus,
	IconTrash,
} from "@tabler/icons-react";
import { Link } from "@tanstack/react-router";
import dayjs from "dayjs";
import { type FormEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError } from "@/lib/api";
import { formatDay, formatTimeAgo } from "@/lib/format";
import {
	useAccessTokens,
	useCreateAccessToken,
	useDeleteAccessToken,
	useFeatures,
} from "@/lib/hooks";
import type {
	AccessTokenResponse,
	CreatedAccessTokenResponse,
	TokenAccess,
} from "@/lib/types";
import { palette } from "@/theme";

const DEFAULT_LIFETIME_DAYS = 90;

/** Whether the token has stopped working at `now`. */
export function isExpired(token: AccessTokenResponse, now: Date): boolean {
	return (
		token.expiresAt !== null && Date.parse(token.expiresAt) <= now.getTime()
	);
}

function Chip({ children, color }: { children: string; color?: string }) {
	return (
		<Badge
			size="md"
			tt="none"
			fw={600}
			color={color ?? "gray"}
			variant={color ? "light" : "default"}
		>
			{children}
		</Badge>
	);
}

function AccessTokenRow({ token }: { token: AccessTokenResponse }) {
	const { t, i18n } = useTranslation();
	const remove = useDeleteAccessToken();
	const [confirming, setConfirming] = useState(false);
	const locale = i18n.language;
	const now = new Date();
	const { name } = token;
	const revokeLabel = t("accessTokens.revoke", { name });

	let used = t("accessTokens.neverUsed");
	if (token.lastUsedAt !== null) {
		const ago = formatTimeAgo(token.lastUsedAt, now, locale);
		used =
			ago === null
				? t("accessTokens.usedOn", {
						date: formatDay(token.lastUsedAt, locale),
					})
				: t("accessTokens.usedAgo", { ago });
	}

	return (
		<Box
			component="li"
			py={10}
			style={{ borderBottom: `1px dashed ${palette.border}` }}
		>
			{confirming ? (
				<Stack gap="xs">
					<Text size="sm">{t("accessTokens.confirmRevoke", { name })}</Text>
					{remove.isError && (
						<Alert color="tangerine" icon={<IconAlertCircle size={16} />}>
							{t("accessTokens.revokeError")}
						</Alert>
					)}
					<Group justify="flex-end">
						<Button variant="default" onClick={() => setConfirming(false)}>
							{t("common.cancel")}
						</Button>
						<Button
							color="tangerine"
							loading={remove.isPending}
							onClick={() => remove.mutate(token.id)}
						>
							{t("accessTokens.revokeAction")}
						</Button>
					</Group>
				</Stack>
			) : (
				<Group justify="space-between" wrap="nowrap" align="center">
					<Stack gap={6} miw={0}>
						<Text fw={700} truncate>
							{name}
						</Text>
						<Group gap={6}>
							<Badge
								size="md"
								tt="none"
								variant="default"
								ff="monospace"
								fw={500}
							>
								{`${token.prefix}…`}
							</Badge>
							<Chip
								color={token.access === "readWrite" ? "tangerine" : undefined}
							>
								{t(`accessTokens.access.${token.access}`)}
							</Chip>
							<Chip color={token.lastUsedAt === null ? undefined : "leaf"}>
								{used}
							</Chip>
							{isExpired(token, now) ? (
								<Chip color="tangerine">{t("accessTokens.expired")}</Chip>
							) : (
								<Chip>
									{token.expiresAt === null
										? t("accessTokens.noExpiry")
										: t("accessTokens.expiresOn", {
												date: formatDay(token.expiresAt, locale),
											})}
								</Chip>
							)}
						</Group>
					</Stack>
					<Tooltip label={revokeLabel}>
						<ActionIcon
							variant="subtle"
							color="gray"
							size={44}
							onClick={() => setConfirming(true)}
							aria-label={revokeLabel}
						>
							<IconTrash size={18} />
						</ActionIcon>
					</Tooltip>
				</Group>
			)}
		</Box>
	);
}

function CreateTokenForm({
	onCreated,
	onCancel,
}: {
	onCreated: (created: CreatedAccessTokenResponse) => void;
	onCancel: () => void;
}) {
	const { t, i18n } = useTranslation();
	const create = useCreateAccessToken();
	const [name, setName] = useState("");
	const [access, setAccess] = useState<TokenAccess>("read");
	const [expiresOn, setExpiresOn] = useState<string | null>(
		dayjs().add(DEFAULT_LIFETIME_DAYS, "day").format("YYYY-MM-DD"),
	);
	const [noExpiry, setNoExpiry] = useState(false);
	const limitReached =
		create.error instanceof ApiError && create.error.status === 409;

	async function handleSubmit(e: FormEvent) {
		e.preventDefault();
		const expiresAt = noExpiry
			? null
			: dayjs(expiresOn).endOf("day").toISOString();
		onCreated(
			await create.mutateAsync({ name: name.trim(), access, expiresAt }),
		);
	}

	return (
		<form onSubmit={(e) => handleSubmit(e).catch(() => {})}>
			<Stack>
				{create.isError && (
					<Alert color="tangerine" icon={<IconAlertCircle size={16} />}>
						{limitReached
							? t("accessTokens.form.limit")
							: t("accessTokens.form.error")}
					</Alert>
				)}
				<TextInput
					label={t("accessTokens.form.name")}
					placeholder={t("accessTokens.form.namePlaceholder")}
					value={name}
					onChange={(e) => setName(e.currentTarget.value)}
					maxLength={100}
					required
					data-autofocus
				/>
				<Stack gap="xs">
					<DateInput
						label={t("accessTokens.form.expiresAt")}
						locale={i18n.language}
						valueFormat="D MMMM YYYY"
						minDate={dayjs().add(1, "day").format("YYYY-MM-DD")}
						value={noExpiry ? null : expiresOn}
						onChange={setExpiresOn}
						disabled={noExpiry}
						required={!noExpiry}
					/>
					<Checkbox
						label={t("accessTokens.form.noExpiry")}
						checked={noExpiry}
						onChange={(e) => setNoExpiry(e.currentTarget.checked)}
					/>
				</Stack>
				<Stack gap={6}>
					<Text size="sm" fw={500}>
						{t("accessTokens.form.access")}
					</Text>
					<SegmentedControl
						fullWidth
						value={access}
						onChange={(value) =>
							setAccess(value === "readWrite" ? value : "read")
						}
						data={[
							{ value: "read", label: t("accessTokens.access.read") },
							{ value: "readWrite", label: t("accessTokens.access.readWrite") },
						]}
					/>
					<Text size="xs" c="dimmed">
						{t("accessTokens.form.readWriteHint")}
					</Text>
				</Stack>
				<Group justify="flex-end">
					<Button variant="default" onClick={onCancel}>
						{t("common.cancel")}
					</Button>
					<Button
						type="submit"
						loading={create.isPending}
						disabled={name.trim() === "" || (!noExpiry && expiresOn === null)}
					>
						{t("common.create")}
					</Button>
				</Group>
			</Stack>
		</form>
	);
}

function CreatedToken({
	token,
	onClose,
}: {
	token: string;
	onClose: () => void;
}) {
	const { t } = useTranslation();
	const features = useFeatures();
	return (
		<Stack>
			<Alert color="gold" icon={<IconAlertCircle size={16} />}>
				{t("accessTokens.created.warning")}
			</Alert>
			<Group
				wrap="nowrap"
				gap="xs"
				p={6}
				pl="sm"
				bg={palette.surfaceMuted}
				style={{ border: `1px solid ${palette.border}`, borderRadius: 14 }}
			>
				<Code
					bg="transparent"
					fz="sm"
					className="flex-1 [overflow-wrap:anywhere]"
					data-testid="created-token"
				>
					{token}
				</Code>
				<CopyButton value={token}>
					{({ copied, copy }) => (
						<Button
							variant="light"
							size="sm"
							onClick={copy}
							leftSection={
								copied ? <IconCheck size={16} /> : <IconCopy size={16} />
							}
						>
							{copied
								? t("accessTokens.created.copied")
								: t("accessTokens.created.copy")}
						</Button>
					)}
				</CopyButton>
			</Group>
			<Group justify="flex-end">
				<Button variant="default" onClick={onClose}>
					{t("common.close")}
				</Button>
				{features.data?.mcp && (
					<Button
						component={Link}
						to="/mcp"
						leftSection={<IconPlugConnected size={18} />}
					>
						{t("accessTokens.created.configure")}
					</Button>
				)}
			</Group>
		</Stack>
	);
}

/** The new-token modal: the form, then the token itself, shown once. */
function CreateTokenModal({
	opened,
	onClose,
}: {
	opened: boolean;
	onClose: () => void;
}) {
	const { t } = useTranslation();
	const [created, setCreated] = useState<string | null>(null);
	const close = () => {
		setCreated(null);
		onClose();
	};
	return (
		<Modal
			opened={opened}
			onClose={close}
			title={
				created === null
					? t("accessTokens.form.title")
					: t("accessTokens.created.title")
			}
		>
			{created === null ? (
				<CreateTokenForm
					onCreated={(response) => setCreated(response.token)}
					onCancel={close}
				/>
			) : (
				<CreatedToken token={created} onClose={close} />
			)}
		</Modal>
	);
}

export function AccessTokensSection() {
	const { t } = useTranslation();
	const tokensQuery = useAccessTokens();
	const features = useFeatures();
	const [creating, setCreating] = useState(false);
	const tokens = tokensQuery.data ?? [];

	return (
		<Paper>
			<Stack>
				<Group justify="space-between" gap="sm">
					<Title order={3} fz={20}>
						{t("accessTokens.title")}
					</Title>
					<Button
						leftSection={<IconPlus size={18} />}
						onClick={() => setCreating(true)}
					>
						{t("accessTokens.add")}
					</Button>
				</Group>
				<Text size="sm" c="dimmed">
					{t("accessTokens.description")}
					{features.data?.mcp && (
						<>
							{" "}
							<Anchor component={Link} to="/mcp" size="sm" fw={600}>
								{t("accessTokens.mcpLink")}
							</Anchor>
						</>
					)}
				</Text>

				{tokensQuery.isLoading && (
					<Group justify="center">
						<Loader size="sm" />
					</Group>
				)}
				{tokensQuery.isError && (
					<Alert color="tangerine" icon={<IconAlertCircle size={16} />}>
						{t("accessTokens.fetchError")}
					</Alert>
				)}
				{tokensQuery.isSuccess &&
					(tokens.length === 0 ? (
						<Text size="sm" c="dimmed">
							{t("accessTokens.empty")}
						</Text>
					) : (
						<Box component="ul" m={0} p={0} className="list-none">
							{tokens.map((token) => (
								<AccessTokenRow key={token.id} token={token} />
							))}
						</Box>
					))}
			</Stack>
			<CreateTokenModal opened={creating} onClose={() => setCreating(false)} />
		</Paper>
	);
}
