//! The token half of the share API: checking a bearer token, issuing a
//! login code to a signed-in browser and exchanging that code for a token.

use super::run::{json, token_error};
use super::tokens::{code_digest, digest, new_secret, random_id, same, split, token_text};
use super::upload::DRAWS;
use super::{Answer, Refusal, Sharing, TokenCheck, log_domain_refusal};
use flare_contract::{ApiCode, ExchangeRequest, TokenIssued, utc};
use flare_core::{
    Digest, LoginCode, NewToken, Principal, Timestamp, TokenId, TokenLabel, TokenStore,
    TokenStoreError,
};
use secrecy::SecretString;

impl<S, G, R, C, U, T, X, M, K, F, E, P, A> Sharing<S, G, R, C, U, T, X, M, K, F, E, P, A>
where
    T: TokenStore,
{
    pub(super) async fn checked(&self, token: &SecretString, now: Timestamp) -> TokenCheck {
        let Some((id, presented)) = split(token) else {
            return TokenCheck::NotOurs;
        };
        let stored = match self.tokens.get(&id).await {
            Ok(stored) => stored,
            Err(TokenStoreError::NotFound) => return TokenCheck::Refused(ApiCode::SignInNeeded),
            Err(_) => return TokenCheck::Refused(ApiCode::TokensUnavailable),
        };
        let owner = stored.owner();
        if !same(stored.digest(), &presented) || !stored.is_active(now) {
            return TokenCheck::Refused(ApiCode::SignInNeeded);
        }
        let admitted = self
            .admit
            .admits(owner, stored.email(), stored.admit_domain());
        if let Err(refusal) = admitted {
            log_domain_refusal("token", refusal);
            return TokenCheck::Refused(ApiCode::SignInNeeded);
        }
        let email = stored.email().cloned();
        let principal = Principal::with_person(owner.principal_id(), owner.clone(), email);
        TokenCheck::Principal(principal.with_admit_domain(stored.admit_domain().cloned()))
    }

    pub(super) async fn code(
        &self,
        who: &Principal,
        port: u16,
        session: Option<Digest>,
        now: Timestamp,
    ) -> Result<SecretString, ApiCode> {
        let owner = self.caller(who)?;
        for _ in 0..DRAWS {
            let code = new_secret().ok_or(ApiCode::TokensUnavailable)?;
            let login = LoginCode::new(digest(&code), owner.clone(), port, now)
                .with_email(who.email().cloned())
                .with_admit_domain(who.admit_domain().cloned());
            match self.tokens.issue_code(login, session).await {
                Ok(()) => return Ok(code),
                Err(TokenStoreError::Taken) => {}
                Err(error) => return Err(token_error(error)),
            }
        }
        Err(ApiCode::TokensUnavailable)
    }

    pub(super) async fn exchanged(&self, request: ExchangeRequest, now: Timestamp) -> Answer {
        let label = TokenLabel::try_from(request.label.as_str()).map_err(|error| Refusal {
            code: ApiCode::BadBody,
            detail: Some(error.to_string()),
            share: None,
            errors: Vec::new(),
            changed: Vec::new(),
        })?;
        let code = code_digest(&request.code).ok_or(ApiCode::CodeRefused)?;
        let (used, spent) = self
            .tokens
            .use_code(&code, now)
            .await
            .map_err(token_error)?;
        // A login code acts for a person, so its exchange asks the rule.
        let admitted =
            self.admit
                .admits(&used.owner, used.email.as_ref(), used.admit_domain.as_ref());
        if let Err(refusal) = admitted {
            log_domain_refusal("code", refusal);
            return Err(ApiCode::CodeRefused.into());
        }
        for _ in 0..DRAWS {
            let id = TokenId::from_random(random_id().ok_or(ApiCode::TokensUnavailable)?);
            let secret = new_secret().ok_or(ApiCode::TokensUnavailable)?;
            let token = NewToken::new(
                id.clone(),
                digest(&secret),
                used.owner.clone(),
                label.clone(),
                now,
            )
            .with_email(used.email.clone())
            .with_admit_domain(used.admit_domain.clone());
            let expires = token.clone().stored().expires();
            match self.tokens.create(token, &spent).await {
                Ok(_) => {
                    let issued = TokenIssued {
                        id: id.as_str().to_owned(),
                        token: token_text(&id, &secret),
                        owner: used.owner.as_str().to_owned(),
                        label: label.as_str().to_owned(),
                        expires: utc(expires.as_secs()),
                    };
                    return json(201, &issued);
                }
                Err(TokenStoreError::Taken) => {}
                Err(error) => return Err(token_error(error).into()),
            }
        }
        Err(ApiCode::TokensUnavailable.into())
    }
}
