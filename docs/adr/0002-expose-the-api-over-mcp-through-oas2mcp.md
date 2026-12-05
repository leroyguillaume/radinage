# 0002. Expose the API over MCP through oas2mcp

- **Status**: accepted
- **Date**: 2026-12-05

## Context

[ADR-0001](0001-drop-the-mcp-server.md) removed `radinage-mcp` because it cost
as much as a real component, with its crate, its image, its chart templates
and its `rmcp` advisories, while nothing used it.

Using an AI assistant to analyse one's accounts is now a wanted use. The API
authenticates with access tokens, read-only or read-write, that a user creates
and revokes from the webapp. Those tokens are sent as an ordinary bearer token,
so an MCP client can carry one.

[oas2mcp](https://github.com/therealm-tech/oas2mcp) is a maintained, published
proxy that turns an OpenAPI document into MCP tools and can forward the
client's `Authorization` header to the API. It ships its own image and Helm
chart.

## Decision

We expose the API to MCP clients through oas2mcp, run as an optional
dependency of the Helm chart (`oas2mcp.enabled`), never as code in this
repository. It reads the API's `/openapi.json`, relays each client's access
token unchanged, and leaves out the `Auth`, `Users` and `Access tokens` tags.
The API keeps every authorization decision.

Deploying oas2mcp and advertising an MCP server are separate switches: the
API's `MCP_ENABLED` and `MCP_URL` only tell the webapp where clients connect,
wherever that server runs.

## Consequences

- No MCP code, image or protocol dependency to maintain here: a new API
  endpoint becomes a tool through the OpenAPI document alone.
- The chart depends on an external chart and image, pinned in `Chart.lock`,
  and follows its release cadence and its advisories.
- oas2mcp's values are not templated, so its defaults assume a release named
  `radinage`, the API's port 3000 and the `/api` root path; any other
  deployment sets them by hand.
- Tool names and descriptions are the API's operation ids and OpenAPI
  descriptions, so what the AI sees is only as good as the API documentation.
- Clients that only connect through OAuth, such as claude.ai's connectors,
  cannot use it: authentication is a token configured by hand in the client.

## Alternatives considered

- **Bring `radinage-mcp` back**: the costs that ADR-0001 removed it for come
  back with it.
- **Make the API speak MCP itself**: a second protocol inside the API process
  and an MCP library to keep patched, for what a generic proxy does from the
  OpenAPI document.
- **OAuth with an identity provider in front of the API**: the only way to
  reach OAuth-only clients, but a new component that also changes how the
  webapp logs in, too heavy for a personal deployment.
