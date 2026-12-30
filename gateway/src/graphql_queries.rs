//! Client GraphQL documents used for embedded-gateway parity tests.

/// Matches Python `gateway/test_gateway.py` and warp `get_user.rs` (trimmed to embedded surface).
pub const GET_USER_CLIENT: &str = r#"
query GetUser($requestContext: RequestContext!) {
  user(requestContext: $requestContext) {
    ... on UserOutput {
      apiKeyOwnerType
      principalType
      user {
        anonymousUserInfo {
          anonymousUserType
          linkedAt
          personalObjectLimits {
            envVarLimit
            notebookLimit
            workflowLimit
          }
        }
        experiments
        globalSkills
        isOnWorkDomain
        isOnboarded
        profile {
          displayName
          email
          needsSsoLink
          photoUrl
          uid
        }
        llms {
          agentMode {
            defaultId
            preferredCodexModelId
            choices {
              id
              displayName
              baseModelName
              reasoningLevel
              description
              visionSupported
              usageMetadata {
                creditMultiplier
                requestMultiplier
              }
              spec {
                cost
                quality
                speed
              }
              provider
              hostConfigs {
                enabled
                modelRoutingHost
              }
              pricing {
                discountPercentage
              }
              contextWindow {
                isConfigurable
                min
                max
                default
              }
            }
          }
          planning {
            defaultId
            choices {
              id
            }
          }
          coding {
            defaultId
            choices {
              id
            }
          }
          cliAgent {
            defaultId
            choices {
              id
            }
          }
          computerUseAgent {
            defaultId
            choices {
              id
            }
          }
        }
        aiCreditAvailability {
          available
          denialReason
          creditSource
        }
        workspaces {
          uid
          name
          members {
            uid
            email
            role
            isDisabled
          }
        }
        availableHarnesses {
          harnesses {
            harness
            displayName
          }
        }
      }
    }
  }
}
"#;

pub const GET_WORKSPACES_METADATA: &str = r#"
query GetWorkspacesMetadataForUser($requestContext: RequestContext!) {
  user(requestContext: $requestContext) {
    ... on UserOutput {
      user {
        profile {
          uid
        }
        aiCreditAvailability {
          available
          denialReason
          creditSource
        }
        billingMetadata {
          tier {
            chargeUnit
            purchaseAddOnCreditsPolicy {
              enabled
              premiumEnabled
              pricePremiumBps
            }
          }
        }
        workspaces {
          uid
          name
        }
      }
    }
  }
}
"#;

/// Subset of warp `ExecutionBootstrap` (task + taskSecrets + executionConfig).
pub const EXECUTION_BOOTSTRAP: &str = r#"
query ExecutionBootstrap(
  $executionId: ID!
  $supportsAssignmentCommands: Boolean!
  $supportsDeferredRepositories: Boolean!
  $supportsSessionAgentMessages: Boolean!
  $supportsSessionLifecycleEvents: Boolean!
  $secretsInput: TaskSecretsInput!
  $taskInput: TaskInput!
  $requestContext: RequestContext!
) {
  taskSecrets(input: $secretsInput, requestContext: $requestContext) {
    __typename
    ... on TaskSecretsOutput {
      secrets { name }
      gateway {
        version
        modelId
        protocol
        baseUrl
        model
        credential { type apiKey }
      }
      responseContext { serverVersion }
    }
  }
  task(input: $taskInput, requestContext: $requestContext) {
    __typename
    ... on TaskOutput {
      task {
        taskId
        attachments { filename }
        executionConfig(
          executionId: $executionId
          supportsAssignmentCommands: $supportsAssignmentCommands
          supportsDeferredRepositories: $supportsDeferredRepositories
          supportsAgentHooks: true
          supportsDeferredAgentHooks: $supportsDeferredRepositories
          supportsSessionAgentMessages: $supportsSessionAgentMessages
          supportsSessionLifecycleEvents: $supportsSessionLifecycleEvents
        ) {
          taskId
          executionId
          harness
          mcpServersJson
          repositories { forge owner name }
          setupCommands
          agentHookSources { path }
        }
      }
      responseContext { serverVersion }
    }
  }
}
"#;

pub const GET_USER_SETTINGS: &str = r#"
query GetUserSettings($requestContext: RequestContext!) {
  user(requestContext: $requestContext) {
    __typename
    ... on UserOutput {
      user {
        settings {
          isCloudConversationStorageEnabled
          isCrashReportingEnabled
          isTelemetryEnabled
        }
      }
    }
  }
}
"#;

pub const UPDATED_CLOUD_OBJECTS: &str = r#"
query UpdatedCloudObjects($input: UpdatedCloudObjectsInput!, $requestContext: RequestContext!) {
  updatedCloudObjects(input: $input, requestContext: $requestContext) {
    __typename
    ... on UpdatedCloudObjectsOutput {
      deletedObjectUids {
        folderUids
        genericStringObjectUids
      }
      genericStringObjects {
        format
        serializedModel
        metadata { uid }
      }
      responseContext { serverVersion }
    }
  }
}
"#;

pub const LIST_MANAGED_SECRETS: &str = r#"
query ListManagedSecrets($input: ManagedSecretsInput!, $requestContext: RequestContext!) {
  managedSecrets(input: $input, requestContext: $requestContext) {
    __typename
    ... on ManagedSecretsOutput {
      managedSecrets { name createdAt }
      responseContext { serverVersion }
    }
  }
}
"#;