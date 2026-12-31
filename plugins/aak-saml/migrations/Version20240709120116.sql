DROP INDEX UNIQ_964F38A8BC224C3 ON kimai2_aak_saml_team_meta;
CREATE UNIQUE INDEX UNIQ_964F38A8BC224C3CE4DBC4E ON kimai2_aak_saml_team_meta (org_unit_id, manager_email);
