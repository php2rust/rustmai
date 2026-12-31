ALTER TABLE
  kimai2_aak_saml_claims_log
ADD
  last_saml_login_at DATETIME NOT NULL COMMENT '(DC2Type:datetime_immutable)'
AFTER
  saml_user_email;
CREATE VIEW
  kimai2_aak_saml_claims_users_view
AS SELECT
  u.username, u.alias, u.last_login, log.last_saml_login_at, log.logged_at, log.claims, log.exceptionMessage,
  sub.username AS supervisor_email, sub.alias AS supervisor_name
FROM
  kimai2_users u
LEFT JOIN
  kimai2_aak_saml_claims_log log on u.username = log.saml_user_email
INNER JOIN
  kimai2_users sub ON u.supervisor_id = sub.id;
