-- Les sessions qui attendent leur effacement (docs/perf/effacements.md) :
-- la purge et la recherche de la prochaine échéance les trouvent sans
-- parcourir tout l'historique. L'index est presque toujours vide, et les
-- points de contrôle du suivi ne touchent pas `purge_after` : il ne coûte
-- rien aux écritures d'une partie.
CREATE INDEX session_purge ON session (purge_after) WHERE purge_after IS NOT NULL;
