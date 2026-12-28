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