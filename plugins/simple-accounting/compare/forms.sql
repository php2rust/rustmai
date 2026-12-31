DELETE FROM kimai2_partial_billing_entry;
INSERT INTO kimai2_partial_billing_entry (id, project_id, amount, created_at, comment) VALUES
  (1, 1, 1250.5, '2026-01-31 23:30:00', 'First'), (2, 1, 10, '2026-03-01 00:00:00', NULL);
