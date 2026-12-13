# radinage

![Version: 1.11.0](https://img.shields.io/badge/Version-1.11.0-informational?style=flat-square) ![Type: application](https://img.shields.io/badge/Type-application-informational?style=flat-square) ![AppVersion: 2.5.0](https://img.shields.io/badge/AppVersion-2.5.0-informational?style=flat-square)

A personal bank account tracking application

See the [root README](../../README.md) for what radinage is and how to deploy it.

## Requirements

| Repository | Name | Version |
|------------|------|---------|
| oci://ghcr.io/therealm-tech/charts | oas2mcp | 1.3.0 |

## Values

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| apps.api.adminPasswordSecret | object | `{"annotations":{},"create":true,"key":"password","labels":{},"name":""}` | Admin password secret |
| apps.api.adminPasswordSecret.annotations | object | `{}` | Extra annotations for the Secret |
| apps.api.adminPasswordSecret.create | bool | `true` | Create the secret (Helm generates a random value, kept across upgrades) |
| apps.api.adminPasswordSecret.key | string | `"password"` | Key inside the Secret |
| apps.api.adminPasswordSecret.labels | object | `{}` | Extra labels for the Secret |
| apps.api.adminPasswordSecret.name | string | `""` | Secret name (defaults to `<release>-admin-password`) |
| apps.api.adminUsername | string | `"admin"` | Admin account username |
| apps.api.affinity | object | `{}` | API affinity — override `global.affinity` |
| apps.api.autoscaling | object | `{}` | API autoscaling — override `global.autoscaling` |
| apps.api.containerSecurityContext | object | `{}` | API container security context — override `global.containerSecurityContext` |
| apps.api.corsOrigins | string | `""` | Allowed CORS origins (comma-separated) |
| apps.api.databaseSecret | object | `{"key":"url","name":"radinage-db"}` | Existing Secret holding the database connection string |
| apps.api.databaseSecret.key | string | `"url"` | Key inside the Secret |
| apps.api.databaseSecret.name | string | `"radinage-db"` | Secret name |
| apps.api.enabled | bool | `true` | Set to false to skip deploying the API |
| apps.api.extraEnv | list | `[]` | API additional environment variables |
| apps.api.extraVolumeMounts | list | `[]` | API additional volume mounts for the container |
| apps.api.extraVolumes | list | `[]` | API additional volumes to mount |
| apps.api.image | object | `{"pullPolicy":"","repository":"radinage-api","tag":""}` | API container image — override `global.image` |
| apps.api.image.pullPolicy | string | `""` | Image pull policy — override `global.image.pullPolicy` |
| apps.api.image.repository | string | `"radinage-api"` | Image repository |
| apps.api.image.tag | string | `""` | Image tag — override `global.image.tag` |
| apps.api.imagePullSecrets | list | `[]` | API image pull secrets — override `global.imagePullSecrets` |
| apps.api.invitationExpirationSecs | string | `"259200"` | Lifetime of invitation and password-reset links in seconds |
| apps.api.logJson | bool | `false` | Emit logs in JSON format |
| apps.api.maxAccessTokensPerUser | string | `"20"` | Maximum number of access tokens per user |
| apps.api.maxAccountsPerUser | string | `"20"` | Maximum number of accounts per user |
| apps.api.maxBudgetsPerUser | string | `"100"` | Maximum number of budgets per user |
| apps.api.maxCategoriesPerUser | string | `"50"` | Maximum number of categories per user |
| apps.api.maxIgnoreRulesPerUser | string | `"100"` | Maximum number of ignore rules per user |
| apps.api.maxImportProfilesPerUser | string | `"20"` | Maximum number of import profiles per user |
| apps.api.maxTransferRulesPerUser | string | `"100"` | Maximum number of transfer rules per user |
| apps.api.mcp | object | `{"enabled":false,"url":""}` | MCP integration. Independent of `oas2mcp.enabled`: the API only advertises the server, which can be deployed elsewhere |
| apps.api.mcp.enabled | bool | `false` | Turn on the API's MCP feature flag (`MCP_ENABLED`) |
| apps.api.mcp.url | string | `""` | Public URL of the MCP endpoint (`MCP_URL`), e.g. `https://mcp.radinage.example.com/mcp`. Required when `enabled` is true |
| apps.api.nodeSelector | object | `{}` | API node selector — override `global.nodeSelector` |
| apps.api.podAnnotations | object | `{}` | API pod annotations — override `global.podAnnotations` |
| apps.api.podLabels | object | `{}` | API pod labels — override `global.podLabels` |
| apps.api.podSecurityContext | object | `{}` | API pod security context — override `global.podSecurityContext` |
| apps.api.port | int | `3000` | API container port |
| apps.api.probes | object | `{"liveness":{"httpGet":{"path":"/api/health","port":"http"},"initialDelaySeconds":5,"periodSeconds":10},"readiness":{"httpGet":{"path":"/api/health","port":"http"},"initialDelaySeconds":5,"periodSeconds":5}}` | API liveness and readiness probes |
| apps.api.probes.liveness | object | `{"httpGet":{"path":"/api/health","port":"http"},"initialDelaySeconds":5,"periodSeconds":10}` | Liveness probe configuration |
| apps.api.probes.readiness | object | `{"httpGet":{"path":"/api/health","port":"http"},"initialDelaySeconds":5,"periodSeconds":5}` | Readiness probe configuration |
| apps.api.replicaCount | string | `""` | API replica count — override `global.replicaCount` |
| apps.api.resources | object | `{}` | API resource requests and limits — override `global.resources` |
| apps.api.revisionHistoryLimit | string | `""` | API revision history limit — override `global.revisionHistoryLimit` |
| apps.api.rootPath | string | `"api"` | Root path prefix for API routes |
| apps.api.service | object | `{}` | API service — override `global.service` |
| apps.api.serviceAccount | object | `{}` | API ServiceAccount — override `global.serviceAccount` |
| apps.api.sessionLifetimeSecs | string | `"86400"` | Session lifetime in seconds, from login to the token's expiry |
| apps.api.tolerations | list | `[]` | API tolerations — override `global.tolerations` |
| apps.api.volumeMounts | list | `[]` | API volume mounts for the container |
| apps.api.volumes | list | `[]` | API volumes to mount |
| apps.api.webappUrl | string | `""` | Base URL of the web application (used for invitation links). Defaults to `<protocol>://<global.domain><ingress.apps.webapp.path>` |
| apps.webapp.affinity | object | `{}` | Webapp affinity — override `global.affinity` |
| apps.webapp.apiHost | string | `""` | Upstream API host:port used by nginx proxy_pass. Defaults to the cluster-internal service: `<release>-api:<apps.api.port>`. |
| apps.webapp.autoscaling | object | `{}` | Webapp autoscaling — override `global.autoscaling` |
| apps.webapp.containerSecurityContext | object | `{}` | Webapp container security context — override `global.containerSecurityContext` |
| apps.webapp.enabled | bool | `true` | Set to false to skip deploying the webapp |
| apps.webapp.extraEnv | list | `[]` | Webapp additional environment variables |
| apps.webapp.extraVolumeMounts | list | `[]` | Webapp additional volume mounts for the container |
| apps.webapp.extraVolumes | list | `[]` | Webapp additional volumes to mount |
| apps.webapp.image | object | `{"pullPolicy":"","repository":"radinage-webapp","tag":""}` | Webapp container image — override `global.image` |
| apps.webapp.image.pullPolicy | string | `""` | Image pull policy — override `global.image.pullPolicy` |
| apps.webapp.image.repository | string | `"radinage-webapp"` | Image repository |
| apps.webapp.image.tag | string | `""` | Image tag — override `global.image.tag` |
| apps.webapp.imagePullSecrets | list | `[]` | Webapp image pull secrets — override `global.imagePullSecrets` |
| apps.webapp.nodeSelector | object | `{}` | Webapp node selector — override `global.nodeSelector` |
| apps.webapp.podAnnotations | object | `{}` | Webapp pod annotations — override `global.podAnnotations` |
| apps.webapp.podLabels | object | `{}` | Webapp pod labels — override `global.podLabels` |
| apps.webapp.podSecurityContext | object | `{}` | Webapp pod security context — override `global.podSecurityContext` |
| apps.webapp.port | int | `8080` | Webapp container port |
| apps.webapp.probes | object | `{"liveness":{"httpGet":{"path":"/","port":"http"},"initialDelaySeconds":5,"periodSeconds":10},"readiness":{"httpGet":{"path":"/","port":"http"},"initialDelaySeconds":5,"periodSeconds":5}}` | Webapp liveness and readiness probes |
| apps.webapp.probes.liveness | object | `{"httpGet":{"path":"/","port":"http"},"initialDelaySeconds":5,"periodSeconds":10}` | Liveness probe configuration |
| apps.webapp.probes.readiness | object | `{"httpGet":{"path":"/","port":"http"},"initialDelaySeconds":5,"periodSeconds":5}` | Readiness probe configuration |
| apps.webapp.replicaCount | string | `""` | Webapp replica count — override `global.replicaCount` |
| apps.webapp.resources | object | `{}` | Webapp resource requests and limits — override `global.resources` |
| apps.webapp.revisionHistoryLimit | string | `""` | Webapp revision history limit — override `global.revisionHistoryLimit` |
| apps.webapp.service | object | `{}` | Webapp service — override `global.service` |
| apps.webapp.serviceAccount | object | `{}` | Webapp ServiceAccount — override `global.serviceAccount` |
| apps.webapp.tolerations | list | `[]` | Webapp tolerations — override `global.tolerations` |
| apps.webapp.volumeMounts | list | `[{"mountPath":"/tmp","name":"tmp","subPath":"tmp"},{"mountPath":"/etc/nginx/conf.d","name":"nginx-conf-d"}]` | Webapp volume mounts for the container |
| apps.webapp.volumes | list | `[{"emptyDir":{},"name":"tmp"},{"emptyDir":{},"name":"nginx-conf-d"}]` | Webapp volumes to mount |
| global.affinity | object | `{}` | Affinity rules for pod scheduling |
| global.autoscaling | object | `{"enabled":false,"maxReplicas":3,"minReplicas":1,"targetCPUUtilizationPercentage":80}` | Horizontal Pod Autoscaler configuration |
| global.autoscaling.enabled | bool | `false` | Enable autoscaling |
| global.autoscaling.maxReplicas | int | `3` | Maximum number of replicas |
| global.autoscaling.minReplicas | int | `1` | Minimum number of replicas |
| global.autoscaling.targetCPUUtilizationPercentage | int | `80` | Target CPU utilization percentage |
| global.containerSecurityContext | object | `{"allowPrivilegeEscalation":false,"capabilities":{"drop":["ALL"]},"readOnlyRootFilesystem":true}` | Container-level security context (restricted by default) |
| global.domain | string | `"radinage.example.com"` | Domain name used by the ingress and to derive URLs |
| global.image | object | `{"pullPolicy":"IfNotPresent","registry":"ghcr.io/leroyguillaume","tag":""}` | Container image defaults |
| global.image.pullPolicy | string | `"IfNotPresent"` | Image pull policy |
| global.image.registry | string | `"ghcr.io/leroyguillaume"` | Image registry |
| global.image.tag | string | `""` | Image tag — overrides the chart `appVersion` |
| global.imagePullSecrets | list | `[]` | Image pull secrets |
| global.logFilter | string | `"info"` | Log level filter shared across apps (e.g. info, debug, warn) |
| global.nodeSelector | object | `{}` | Node selector constraints |
| global.podAnnotations | object | `{}` | Annotations to add to pods |
| global.podLabels | object | `{}` | Labels to add to pods |
| global.podSecurityContext | object | `{"fsGroup":65532,"runAsGroup":65532,"runAsNonRoot":true,"runAsUser":65532,"seccompProfile":{"type":"RuntimeDefault"}}` | Pod-level security context (restricted by default) |
| global.replicaCount | int | `1` | Number of replicas |
| global.resources | object | `{"limits":{"memory":"256Mi"},"requests":{"cpu":"100m","memory":"128Mi"}}` | Container resource requests and limits |
| global.revisionHistoryLimit | int | `10` | Number of old ReplicaSets to retain for rollback |
| global.service | object | `{"type":"ClusterIP"}` | Service configuration |
| global.service.type | string | `"ClusterIP"` | Kubernetes Service type |
| global.serviceAccount | object | `{"annotations":{},"automountServiceAccountToken":false,"create":true}` | ServiceAccount configuration |
| global.serviceAccount.annotations | object | `{}` | Annotations to add to the ServiceAccount |
| global.serviceAccount.automountServiceAccountToken | bool | `false` | Automount the ServiceAccount token |
| global.serviceAccount.create | bool | `true` | Create a ServiceAccount for each app |
| global.tolerations | list | `[]` | Tolerations for pod scheduling |
| ingress.annotations | object | `{}` | Annotations to add to the Ingress |
| ingress.apps.api.path | string | `"/api"` | API URL path |
| ingress.apps.api.pathType | string | `"Prefix"` | API path type (Prefix, Exact, ImplementationSpecific) |
| ingress.apps.webapp.path | string | `"/"` | Webapp URL path |
| ingress.apps.webapp.pathType | string | `"Prefix"` | Webapp path type |
| ingress.apps.webapp.protocol | string | `"https"` | Protocol used to build the webapp URL (http or https) |
| ingress.className | string | `""` | Ingress class name |
| ingress.defaultBackend | string | `"webapp"` | Default backend app (must match a key in `apps`) |
| ingress.enabled | bool | `false` | Enable the Ingress resource |
| ingress.tls | list | `[]` | TLS configuration |
| oas2mcp | object | `{"enabled":false,"oas2mcp":{"baseUrl":"http://radinage-api:3000/api","openapi":{"url":"http://radinage-api:3000/api/openapi.json"},"operations":{"excludeRegex":["^(importOperations|previewImport|importData)$"],"excludeTags":["Auth","Users","Access tokens"]},"upstream":{"forwardHeaders":["Authorization"]}}}` | [oas2mcp](https://github.com/therealm-tech/oas2mcp) subchart, which exposes the API as an MCP server. Independent of `apps.api.mcp.enabled`. Its own values live under `oas2mcp.oas2mcp` |
| oas2mcp.enabled | bool | `false` | Deploy oas2mcp |
| oas2mcp.oas2mcp.baseUrl | string | `"http://radinage-api:3000/api"` | Upstream base URL tool calls are sent to. The document's `servers` is a relative path, so it is set explicitly; same release-name, port and `rootPath` assumptions as `openapi.url` |
| oas2mcp.oas2mcp.openapi | object | `{"url":"http://radinage-api:3000/api/openapi.json"}` | OpenAPI document served as MCP tools |
| oas2mcp.oas2mcp.openapi.url | string | `"http://radinage-api:3000/api/openapi.json"` | URL of the API's OpenAPI document. Not templated: the default assumes a release named `radinage`, the default API port and the default `apps.api.rootPath` |
| oas2mcp.oas2mcp.operations | object | `{"excludeRegex":["^(importOperations|previewImport|importData)$"],"excludeTags":["Auth","Users","Access tokens"]}` | Filters on the operations exposed as tools |
| oas2mcp.oas2mcp.operations.excludeRegex | list | `["^(importOperations|previewImport|importData)$"]` | Operation names that are not exposed as tools: the file uploads, whose content would have to go through the model's context |
| oas2mcp.oas2mcp.operations.excludeTags | list | `["Auth","Users","Access tokens"]` | Operation tags that are not exposed as tools |
| oas2mcp.oas2mcp.upstream | object | `{"forwardHeaders":["Authorization"]}` | Upstream API settings |
| oas2mcp.oas2mcp.upstream.forwardHeaders | list | `["Authorization"]` | Request headers of the MCP client forwarded to the API, so each caller acts with its own access token |

----------------------------------------------
Autogenerated from chart metadata using [helm-docs v1.15.1](https://github.com/norwoodj/helm-docs/releases/v1.15.1)
