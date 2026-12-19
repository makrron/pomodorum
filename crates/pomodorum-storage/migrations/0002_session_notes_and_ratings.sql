-- Añadir notas en vivo y valoración de foco a la tabla sessions

ALTER TABLE sessions ADD COLUMN notes TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN focus_rating TEXT;
