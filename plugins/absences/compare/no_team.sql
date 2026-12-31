-- A team leader without a team, and users without a contract.
-- signs in
-- /en/absences
-- /en/absences/team
-- /en/reporting/absences
-- /en/reporting/absences/export
-- /en/absences/entitlements
-- /en/dashboard/
-- /en/contract
DELETE FROM kimai2_absences;
DELETE FROM kimai2_absences_holidays;
DELETE FROM kimai2_user_preferences WHERE name LIKE 'work\_%' OR name = 'holidays';
