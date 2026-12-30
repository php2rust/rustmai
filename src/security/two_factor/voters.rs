//! What a user can see before the login is complete:
//! `AuthenticationTrustResolver.php`, `TwoFactorInProgressVoter.php` and
//! `TwoFactorAwareAuthenticatedVoter.php` of scheb/2fa-bundle.

use php2rs_compatibility_tools::value::Value;
use symfony_security_core::Error;
use symfony_security_core::authentication::authentication_trust_resolver::AuthenticationTrustResolverInterface;
use symfony_security_core::authentication::token::{TokenInterface, TokenRef};
use symfony_security_core::authentication::{self, token};
use symfony_security_core::authorization::voter::authenticated_voter::{
    IS_AUTHENTICATED, PUBLIC_ACCESS,
};
use symfony_security_core::authorization::voter::voter_interface::{
    ACCESS_ABSTAIN, ACCESS_DENIED, ACCESS_GRANTED, add_reason,
};
use symfony_security_core::authorization::voter::{
    AuthenticatedVoter, CacheableVoterInterface, Vote, VoterInterface,
};

use super::token::CLASS as TOKEN_CLASS;

/// `TwoFactorInProgressVoter::IS_AUTHENTICATED_2FA_IN_PROGRESS`.
const IN_PROGRESS: &str = "IS_AUTHENTICATED_2FA_IN_PROGRESS";

/// `$token instanceof TwoFactorTokenInterface`.
fn is_in_progress(token: &dyn TokenInterface) -> bool {
    token::token_interface::is_instance_of(token, TOKEN_CLASS)
}

/// `AuthenticationTrustResolver`: such a user is not fully signed in.
#[derive(Default)]
pub struct TrustResolver(authentication::AuthenticationTrustResolver);

impl AuthenticationTrustResolverInterface for TrustResolver {
    fn is_authenticated(&self, token: Option<&dyn TokenInterface>) -> bool {
        self.0.is_authenticated(token)
    }

    fn is_remember_me(&self, token: Option<&dyn TokenInterface>) -> bool {
        self.0.is_remember_me(token)
    }

    fn is_full_fledged(&self, token: Option<&dyn TokenInterface>) -> bool {
        !token.is_some_and(is_in_progress) && self.0.is_full_fledged(token)
    }

    fn is_authenticated_recently(&self, token: Option<&dyn TokenInterface>) -> Option<bool> {
        self.0.is_authenticated_recently(token)
    }

    fn is_authenticated_very_recently(&self, token: Option<&dyn TokenInterface>) -> Option<bool> {
        self.0.is_authenticated_very_recently(token)
    }
}

/// `TwoFactorInProgressVoter`.
pub struct TwoFactorInProgressVoter;

impl VoterInterface for TwoFactorInProgressVoter {
    fn vote(
        &self,
        token: &TokenRef,
        _: &Value,
        attributes: &[Value],
        _: Option<&mut Vote>,
    ) -> Result<i32, Error> {
        let is_known = [IN_PROGRESS, PUBLIC_ACCESS]
            .iter()
            .any(|name| attributes.contains(&Value::from(*name)));
        Ok(if is_known && is_in_progress(&**token) {
            ACCESS_GRANTED
        } else {
            ACCESS_ABSTAIN
        })
    }

    fn as_cacheable(&self) -> Option<&dyn CacheableVoterInterface> {
        Some(self)
    }

    fn name(&self) -> String {
        "Scheb\\TwoFactorBundle\\Security\\Authorization\\Voter\\TwoFactorInProgressVoter"
            .to_owned()
    }
}

impl CacheableVoterInterface for TwoFactorInProgressVoter {
    fn supports_attribute(&self, attribute: &str) -> bool {
        [IN_PROGRESS, PUBLIC_ACCESS].contains(&attribute)
    }

    fn supports_type(&self, _: &str) -> bool {
        true
    }
}

/// `TwoFactorAwareAuthenticatedVoter`: `IS_AUTHENTICATED` is not granted
/// before the login is complete.
struct AwareVoter(AuthenticatedVoter);

/// `AuthenticatedVoter` with the rules of this login.
pub fn authenticated_voter() -> Box<dyn VoterInterface> {
    let voter = AuthenticatedVoter::new(Box::new(TrustResolver::default()));
    Box::new(AwareVoter(voter))
}

impl VoterInterface for AwareVoter {
    fn vote(
        &self,
        token: &TokenRef,
        subject: &Value,
        attributes: &[Value],
        mut vote: Option<&mut Vote>,
    ) -> Result<i32, Error> {
        let authenticated = Value::from(IS_AUTHENTICATED);
        if !is_in_progress(&**token) || !attributes.contains(&authenticated) {
            return self.0.vote(token, subject, attributes, vote);
        }
        let mut others = attributes.to_vec();
        others.retain(|attribute| *attribute != authenticated);
        let result = if others.is_empty() {
            ACCESS_ABSTAIN
        } else {
            self.0.vote(token, subject, &others, vote.as_deref_mut())?
        };
        if result != ACCESS_ABSTAIN {
            return Ok(result);
        }
        add_reason(&mut vote, "Two-factor authentication is in progress.");
        Ok(ACCESS_DENIED)
    }

    fn as_cacheable(&self) -> Option<&dyn CacheableVoterInterface> {
        self.0.as_cacheable()
    }

    fn name(&self) -> String {
        self.0.name()
    }
}
