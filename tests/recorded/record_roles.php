<?php

/*
 * Records the names that `RoleType` makes from the text of a user:
 *
 *     docker exec -i kimai-ref php < tests/recorded/record_roles.php > tests/recorded/roles.json
 */

require '/opt/kimai/vendor/autoload.php';

use App\Form\RoleType;
use Symfony\Component\Form\AbstractTypeExtension;
use Symfony\Component\Form\Extension\Core\Type\FormType;
use Symfony\Component\Form\Forms;
use Symfony\Component\OptionsResolver\OptionsResolver;

// The options of the extensions for the validator and the tokens.
$extension = new class() extends AbstractTypeExtension {
    public static function getExtendedTypes(): iterable
    {
        return [FormType::class];
    }

    public function configureOptions(OptionsResolver $resolver): void
    {
        $resolver->setDefined(['constraints', 'csrf_protection', 'csrf_field_name', 'csrf_token_id']);
    }
};
$form = Forms::createFormFactoryBuilder()->addTypeExtension($extension)->getFormFactory()->createBuilder(RoleType::class);
$transformer = $form->get('name')->getModelTransformers()[0];

$names = [];
foreach (['', 'ROLE_WRITER', 'writer', ' role - for writers 2 ', '__a__b__', '123', '_', 'für alle', "a\nb", 'Ünused', '東京 office', 'A-B_C', 'ß', 'aſb'] as $name) {
    $names[] = [$name, $transformer->reverseTransform($name)];
}

echo json_encode(['names' => $names], JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR), "\n";
