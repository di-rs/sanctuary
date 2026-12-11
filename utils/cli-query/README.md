# cli-query

The filter parser and evaluator shared by [jq](../../buildins/jq/README.md) and [yq](../../buildins/yq/README.md). Input adapters deserialize ordered values, then the same evaluator handles path steps, selection, mapping, pipes and rendering order. Neither command launches another data processor.
