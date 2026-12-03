ALTER TABLE supervision_templates
    ADD COLUMN academic_term_id uuid REFERENCES academic_terms(id) ON DELETE CASCADE,
    ADD COLUMN source_template_id uuid REFERENCES supervision_templates(id) ON DELETE RESTRICT,
    ADD CONSTRAINT supervision_templates_term_scope_check CHECK (
        (academic_term_id IS NULL) = (source_template_id IS NULL)
        AND source_template_id IS DISTINCT FROM id
    ),
    ADD CONSTRAINT supervision_templates_term_source_unique UNIQUE (source_template_id, academic_term_id);

CREATE INDEX idx_supervision_templates_academic_term
    ON supervision_templates (academic_term_id) WHERE academic_term_id IS NOT NULL;

CREATE INDEX idx_supervision_observations_template_term
    ON supervision_observations (template_id, academic_term_id);
