/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr.lit;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstGetterProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstKeyValueProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstMethodProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstSetterProp;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPropName;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPropOrSpread;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.clazz.BridgeMethodProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.*;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.*;

/**
 * Generates object literals.
 * <p>
 * An object literal is a {@link LinkedHashMap}, whose keys and values have the declared types of the record. If the
 * target is an interface of the program, the literal is an instance of a class that is generated for it.
 */
public final class ObjectLiteralProcessor extends BaseAstProcessor<Swc4jAstObjectLit> {
    // ACC_PUBLIC | ACC_FINAL | ACC_SUPER | ACC_SYNTHETIC
    private static final int INSTANCE_ACCESS_FLAGS = 0x1031;
    private static final String OBJECT_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils";
    /**
     * The literals with a type assertion, which do not have to have all members.
     */
    private final Set<Swc4jAstObjectLit> assertedLiterals = Collections.newSetFromMap(new WeakHashMap<>());

    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ObjectLiteralProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static InstanceMember findMember(List<InstanceMember> members, String name, MemberKind kind) {
        return members.stream().filter(member -> member.kind == kind && member.name.equals(name)).findFirst().orElse(null);
    }

    /**
     * Has an object literal a method or an accessor, which only an instance of an interface can have.
     */
    private static boolean hasFunctionMember(Swc4jAstObjectLit objectLit) {
        return objectLit.getProps().stream().anyMatch(prop -> prop instanceof Swc4jAstMethodProp
                || prop instanceof Swc4jAstGetterProp || prop instanceof Swc4jAstSetterProp);
    }

    private static boolean hasSpreadElement(Swc4jAstObjectLit objectLit) {
        return objectLit.getProps().stream().anyMatch(prop -> prop instanceof Swc4jAstSpreadElement);
    }

    private static boolean isSymbolExpression(ISwc4jAstExpr expr) {
        if (expr instanceof Swc4jAstIdent ident) {
            return "Symbol".equals(ident.getSym());
        } else if (expr instanceof Swc4jAstMemberExpr memberExpr) {
            // Symbol.iterator, Symbol.asyncIterator, etc.
            return isSymbolExpression(memberExpr.getObj());
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            // Symbol("key")
            return callExpr.getCallee() instanceof ISwc4jAstExpr calleeExpr && isSymbolExpression(calleeExpr);
        }
        return false;
    }

    /**
     * Remember that a literal has a type assertion, so its missing members can be set later.
     *
     * @param expr the expression, in which the elements of arrays and the members of objects are asserted, too
     */
    public void addAssertedLiteral(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstArrayLit arrayLit) {
            arrayLit.getElems().forEach(elem -> elem.ifPresent(element -> addAssertedLiteral(element.getExpr())));
        } else if (innerExpr instanceof Swc4jAstObjectLit objectLit && assertedLiterals.add(objectLit)) {
            for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
                if (prop instanceof Swc4jAstKeyValueProp keyValueProp) {
                    addAssertedLiteral(keyValueProp.getValue());
                }
            }
        }
    }

    /**
     * Add the members of an interface that a spread object can have.
     */
    private void addSpreadMembers(
            Swc4jAstSpreadElement spreadElement, ElementTypes interfaceTypes, List<InstanceMember> members)
            throws Swc4jByteCodeCompilerException {
        checkSpreadExpression(spreadElement, null);
        GenericTypeInfo.ElementType sourceType = compiler.getTypeResolver().inferElementType(spreadElement.getExpr());
        Set<String> names = new HashSet<>();
        for (JavaTypeInfo interfaceInfo : getInterfaceInfos(interfaceTypes)) {
            Set<String> spreadNames = getMemberNames(interfaceInfo);
            if (compiler.getTypeResolver().hasMember(sourceType, "toString")) {
                spreadNames.add("toString");
            }
            for (String name : spreadNames) {
                Presence presence = getPresence(sourceType, name);
                GenericTypeInfo.ElementType type = presence == Presence.ABSENT || !names.add(name)
                        ? null : getMemberType(spreadElement, interfaceTypes, name);
                if (type != null) {
                    boolean isOptional = compiler.getTypeResolver().getOptionalMembers(new GenericTypeInfo.ElementType(
                            "L" + interfaceInfo.getInternalName() + ";", null)).contains(name);
                    members.add(new InstanceMember(
                            name, MemberKind.VALUE, spreadElement, null, type, null, isOptional, presence));
                }
            }
        }
    }

    /** Check extra spread values against the index signature before generating the object. */
    private boolean checkIndexedSpread(Swc4jAstObjectLit literal, Swc4jAstSpreadElement spread, ElementTypes interfaces,
                                       GenericTypeInfo.ElementType expected, boolean required)
            throws Swc4jByteCodeCompilerException {
        var source = compiler.getTypeResolver().inferGenericTypeInfo(spread.getExpr());
        if (source == null || source.getMembers() == null) {
            return true;
        }
        Set<String> replaced = getReplacedNames(literal, spread);
        for (var entry : source.getComparedMembers().entrySet()) {
            String key = entry.getKey();
            if (!replaced.contains(key) && getMemberType(spread, interfaces, key) == null
                    && !LiteralTypeUtils.isFittingType(compiler, entry.getValue(), expected)) {
                if (!required) {
                    return false;
                }
                throw getMismatchException(spread, "Property", key, interfaces.getName(), expected.type(), entry.getValue().type());
            }
        }
        return true;
    }

    /**
     * Check that the type of a key matches the declared one. A numeric literal is a string if there is no declaration.
     */
    private void checkKey(ISwc4jAst ast, String name, String actualType, String keyType)
            throws Swc4jByteCodeCompilerException {
        // A member of an enum is used as its value
        String enumValueType = ValueConversionUtils.getEnumValueType(compiler, actualType);
        String valueType = enumValueType == null || actualType.equals(keyType) ? actualType : enumValueType;
        boolean isNumeric = isNumeric(valueType) && isNumeric(keyType);
        if (!isNumeric && !ArithmeticUtils.isErased(compiler, valueType)
                && !TypeResolver.isAssignable(valueType, keyType)) {
            throw getMismatchException(ast, "Key", name, "Record", keyType, actualType);
        }
    }

    /**
     * Check that an object can be spread. Indexed sources contribute their own enumerable keys.
     */
    private void checkSpreadExpression(Swc4jAstSpreadElement spreadElement, GenericTypeInfo genericTypeInfo)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getTypeResolver().inferTypeFromExpr(spreadElement.getExpr());
        if (type != null && !ArithmeticUtils.isErased(compiler, type)
                && !ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP)
                && !ConstantJavaType.LJAVA_LANG_STRING.equals(type) && !TypeConversionUtils.isArrayDescriptor(type)
                && !ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST)
                && !isDeclaredType(type)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), spreadElement,
                    "The spread source in an object literal must be a Map, but its type is "
                            + TypeConversionUtils.descriptorToTypeName(type));
        }
        GenericTypeInfo sourceTypeInfo = genericTypeInfo == null
                ? null : compiler.getTypeResolver().inferGenericTypeInfo(spreadElement.getExpr());
        if (sourceTypeInfo != null && sourceTypeInfo.isRecord()) {
            checkSpreadTypes(spreadElement, genericTypeInfo, sourceTypeInfo);
        }
    }

    /**
     * Check that the known members of a spread object fit the declared type of the new object.
     */
    private void checkSpreadMembers(
            Swc4jAstSpreadElement spreadElement, GenericTypeInfo targetTypeInfo, Set<String> replacedNames)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo sourceTypeInfo = targetTypeInfo == null
                || AstUtils.stripParentheses(spreadElement.getExpr()) instanceof Swc4jAstObjectLit
                ? null : compiler.getTypeResolver().inferGenericTypeInfo(spreadElement.getExpr());
        if (sourceTypeInfo == null || sourceTypeInfo.getMembers() == null) {
            return;
        }
        for (Map.Entry<String, GenericTypeInfo.ElementType> entry : sourceTypeInfo.getComparedMembers().entrySet()) {
            GenericTypeInfo.ElementType type = targetTypeInfo.getMembers() != null
                    ? targetTypeInfo.getMembers().get(entry.getKey())
                    : targetTypeInfo.isRecord() ? targetTypeInfo.getElementType() : null;
            if (type != null && !replacedNames.contains(entry.getKey())
                    && !LiteralTypeUtils.isFittingType(compiler, entry.getValue(), type)) {
                throw getMismatchException(spreadElement, "Property", entry.getKey(),
                        targetTypeInfo.isRecord() ? "Record" : "the object type", type.type(), entry.getValue().type());
            }
        }
    }

    private void checkSpreadTypes(
            Swc4jAstSpreadElement spreadElement, GenericTypeInfo targetTypeInfo, GenericTypeInfo sourceTypeInfo)
            throws Swc4jByteCodeCompilerException {
        String kind = "key";
        String targetType = TypeConversionUtils.getWrapperType(targetTypeInfo.getKeyType());
        String sourceType = TypeConversionUtils.getWrapperType(sourceTypeInfo.getKeyType());
        // The keys are converted when they are copied
        boolean isConvertedKey = (ConstantJavaType.LJAVA_LANG_STRING.equals(targetType) || isNumeric(targetType))
                && (ConstantJavaType.LJAVA_LANG_STRING.equals(sourceType) || isNumeric(sourceType));
        if (isConvertedKey || ClassHierarchyUtils.isAssignable(compiler, sourceType, targetType)) {
            GenericTypeInfo.ElementType targetValueType = targetTypeInfo.getElementType();
            GenericTypeInfo.ElementType sourceValueType = sourceTypeInfo.getElementType();
            if (targetValueType.genericTypeInfo() != null && sourceValueType.genericTypeInfo() != null
                    && targetValueType.genericTypeInfo().isRecord() && sourceValueType.genericTypeInfo().isRecord()) {
                checkSpreadTypes(spreadElement, targetValueType.genericTypeInfo(), sourceValueType.genericTypeInfo());
                return;
            }
            kind = "value";
            targetType = targetValueType.getBoxedType();
            sourceType = sourceValueType.getBoxedType();
            if (ClassHierarchyUtils.isAssignable(compiler, sourceType, targetType)) {
                return;
            }
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), spreadElement,
                "Spread source has incompatible " + kind + " type: expected "
                        + TypeConversionUtils.descriptorToTypeName(targetType) + ", got "
                        + TypeConversionUtils.descriptorToTypeName(sourceType));
    }

    /**
     * Find a member of an interface that has to have a value.
     */
    private String findMissingMember(JavaTypeInfo typeInfo, Set<String> names) {
        Set<MethodInfo> accessors = new HashSet<>();
        for (Map.Entry<String, PropertyInfo> entry : typeInfo.getProperties().entrySet()) {
            MethodInfo getter = entry.getValue().getter();
            accessors.add(getter);
            accessors.add(entry.getValue().setter());
            if (!JavaTypeInfo.INDEX_PROPERTY.equals(entry.getKey()) && getter != null && !typeInfo.isOptionalMethod(getter) && !names.contains(entry.getKey())) {
                return entry.getKey();
            }
        }
        for (Map.Entry<String, List<MethodInfo>> entry : typeInfo.getMethods().entrySet()) {
            if (!names.contains(entry.getKey()) && entry.getValue().stream().anyMatch(methodInfo ->
                    methodInfo.isAbstract() && !methodInfo.isObjectMethod() && !accessors.contains(methodInfo)
                            && !typeInfo.isOptionalMethod(methodInfo))) {
                return entry.getKey();
            }
        }
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            String name = findMissingMember(parentTypeInfo, names);
            if (name != null) {
                return name;
            }
        }
        return null;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstObjectLit objectLit,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        GenericTypeInfo targetTypeInfo = returnTypeInfo == null ? null : returnTypeInfo.genericTypeInfo();
        Map<String, GenericTypeInfo.ElementType> memberTypes = targetTypeInfo == null ? null : targetTypeInfo.getMembers();
        if (memberTypes != null && targetTypeInfo.hasDeclaredMembers() && !assertedLiterals.contains(objectLit)
                && !(objectLit.getParent() instanceof Swc4jAstSpreadElement)) {
            String missing = LiteralTypeUtils.missingMember(compiler, objectLit, targetTypeInfo);
            if (missing != null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), objectLit, "Missing required property " + missing);
            }
        }
        GenericTypeInfo genericTypeInfo = targetTypeInfo == null || !targetTypeInfo.isRecord() ? null : targetTypeInfo;
        String keyType = genericTypeInfo == null
                ? ConstantJavaType.LJAVA_LANG_STRING : genericTypeInfo.getKeyType();
        GenericTypeInfo.ElementType recordValueType = genericTypeInfo == null ? null : genericTypeInfo.getElementType();
        boolean numeric = keyType != null && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(keyType));
        String mapClass = numeric ? "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumericRecord" : ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP;
        code.newInstance(cp.addClass(mapClass));
        code.dup();
        if (numeric) {
            code.ldc(cp.addClass(TypeConversionUtils.toInternalName(TypeConversionUtils.getWrapperType(keyType))));
        }
        code.invokespecial(cp.addMethodRef(mapClass, ConstantJavaMethod.METHOD_INIT,
                numeric ? "(Ljava/lang/Class;)V" : ConstantJavaDescriptor.__V));
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            Set<String> replacedNames = getReplacedNames(objectLit, prop);
            if (prop instanceof Swc4jAstSpreadElement spreadElement) {
                checkSpreadExpression(spreadElement, genericTypeInfo);
                checkSpreadMembers(spreadElement, targetTypeInfo, replacedNames);
                code.dup();
                if (targetTypeInfo != null
                        && AstUtils.stripParentheses(spreadElement.getExpr()) instanceof Swc4jAstObjectLit spreadLit
                        && !hasFunctionMember(spreadLit)
                        && Collections.disjoint(getNames(spreadLit.getProps()), replacedNames)) {
                    // The declared types are the context of the members of the literal
                    generate(code, classWriter, spreadLit, returnTypeInfo);
                } else {
                    compiler.getExpressionProcessor().generateValue(
                            code, classWriter, spreadElement.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
                }
                // An object without declared keys has the keys of the record that it is a copy of
                GenericTypeInfo literalTypeInfo = targetTypeInfo != null ? genericTypeInfo : inferTypeInfo(objectLit);
                String copiedKeyType = literalTypeInfo == null || !literalTypeInfo.isRecord()
                        ? ConstantJavaType.LJAVA_LANG_STRING : literalTypeInfo.getKeyType();
                code.ldc(cp.addClass(TypeConversionUtils.toInternalName(
                        TypeConversionUtils.getWrapperType(copiedKeyType))));
                boolean isConverted = recordValueType != null
                        && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(recordValueType.type());
                if (isConverted) {
                    code.ldc(cp.addClass(TypeConversionUtils.toInternalName(recordValueType.getBoxedType())));
                } else {
                    code.aconst_null();
                }
                boolean isReplaced = isConverted && !replacedNames.isEmpty();
                if (isReplaced) {
                    generateNames(code, classWriter, List.copyOf(replacedNames));
                }
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "copyMembers",
                        "(Ljava/util/Map;Ljava/lang/Object;Ljava/lang/Class;Ljava/lang/Class;"
                                + (isReplaced ? "[Ljava/lang/String;" : "") + ")V"));
                generateMemberConversion(code, classWriter, memberTypes, replacedNames);
                continue;
            }
            code.dup();
            String name;
            ISwc4jAstExpr valueExpr;
            if (prop instanceof Swc4jAstKeyValueProp keyValueProp) {
                name = generateKey(code, classWriter, keyValueProp.getKey(), genericTypeInfo == null, keyType);
                valueExpr = keyValueProp.getValue();
            } else if (prop instanceof Swc4jAstIdent ident) {
                name = ident.getSym();
                checkKey(ident, name, ConstantJavaType.LJAVA_LANG_STRING, keyType);
                code.ldc(cp.addString(name));
                valueExpr = ident;
            } else if (prop instanceof Swc4jAstMethodProp methodProp && memberTypes != null
                    && isFunctionMember(memberTypes, methodProp)) {
                // The type of the object says how the function is called
                name = AstUtils.extractPropertyName(methodProp.getKey());
                code.ldc(cp.addString(name));
                valueExpr = Swc4jAstFnExpr.create(methodProp.getFunction());
            } else {
                throw getUnsupportedException(prop);
            }
            GenericTypeInfo.ElementType valueType = recordValueType;
            if (memberTypes != null) {
                valueType = name == null ? null : memberTypes.get(name);
            }
            valueType = name != null && replacedNames.contains(name) ? null : valueType;
            if (valueType != null && !isConvertibleValue(valueExpr, valueType)) {
                throw getMismatchException(valueExpr, "Property", name,
                        memberTypes == null ? "Record" : "the object type", valueType.type(),
                        compiler.getTypeResolver().inferTypeFromExpr(valueExpr));
            }
            compiler.getExpressionProcessor().generateElement(code, classWriter, valueExpr, valueType);
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP, ConstantJavaMethod.METHOD_PUT,
                    ConstantJavaDescriptor.LJAVA_LANG_OBJECT_LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
            code.pop();
        }
    }

    /**
     * Call the function of an accessor, which is on the stack.
     */
    private void generateAccessorCall(
            CodeBuilder code, ClassWriter instanceWriter, InstanceMember accessor, MethodInfo methodInfo)
            throws Swc4jByteCodeCompilerException {
        if (accessor.kind == MemberKind.SETTER) {
            String type = accessor.accessorType.type();
            CodeGeneratorUtils.loadParameter(code, 1, type);
        }
        String functionType = TypeConversionUtils.descriptorToInternalName(accessor.type.type());
        var samInfo = compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(functionType);
        CallUtils.generateInterfaceCall(
                code, instanceWriter, functionType, samInfo.methodName(), samInfo.methodDescriptor());
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
    }

    /**
     * Remove the accessors of a property that gets a value.
     */
    private void generateAccessorRemoval(
            CodeBuilder code, ClassWriter classWriter, String className, int instanceSlot, String name,
            List<InstanceMember> members) {
        for (MemberKind kind : List.of(MemberKind.GETTER, MemberKind.SETTER)) {
            InstanceMember accessor = findMember(members, name, kind);
            if (accessor != null) {
                code.aload(instanceSlot);
                code.aconst_null();
                code.putfield(classWriter.getConstantPool().addFieldRef(
                        className, accessor.getFieldName(), accessor.type.type()));
            }
        }
    }

    /**
     * Generate the getters and the setters of the literal, which call the functions in the fields. A property can get a
     * value after its accessors, for example by a spread object, and the value replaces them then.
     */
    private void generateAccessors(
            ClassWriter instanceWriter, Swc4jAstObjectLit objectLit, JavaTypeInfo typeInfo, List<InstanceMember> members)
            throws Swc4jByteCodeCompilerException {
        Set<String> names = new LinkedHashSet<>();
        members.stream().filter(member -> member.accessorType != null).forEach(member -> names.add(member.name));
        for (String name : names) {
            InstanceMember getter = findMember(members, name, MemberKind.GETTER);
            InstanceMember setter = findMember(members, name, MemberKind.SETTER);
            boolean hasValue = typeInfo.getField(name) != null;
            List<PropertyInfo> properties = typeInfo.getParentTypeInfos().stream()
                    .map(parentTypeInfo -> compiler.getMemberResolver().findProperty(parentTypeInfo.getInternalName(), name))
                    .filter(Objects::nonNull).map(MemberResolver.ResolvedProperty::propertyInfo).toList();
            MethodInfo getterInfo = null;
            MethodInfo setterInfo = null;
            if (getter != null) {
                String type = getter.accessorType.type();
                // The method has the name of the interface, which can differ from the usual one
                String methodName = properties.stream().map(PropertyInfo::getter).filter(Objects::nonNull)
                        .map(MethodInfo::methodName).findFirst().orElseGet(() -> JvmNameUtils.getGetterName(
                                name, ConstantJavaType.ABBR_BOOLEAN.equals(type)));
                getterInfo = new MethodInfo(methodName, "()" + type, type, false, false);
                generateGetter(instanceWriter, objectLit, typeInfo, getter, getterInfo, hasValue);
            }
            Optional<String> setterName = properties.stream().map(PropertyInfo::setter).filter(Objects::nonNull)
                    .map(MethodInfo::methodName).findFirst();
            if (setter != null || hasValue && setterName.isPresent()) {
                String type = (setter != null ? setter : getter).accessorType.type();
                setterInfo = new MethodInfo(setterName.orElseGet(() -> JvmNameUtils.getSetterName(name)),
                        "(" + type + ")V", ConstantJavaType.ABBR_VOID, false, false);
                generateSetter(instanceWriter, objectLit, typeInfo, getter, setter, setterInfo, hasValue);
            }
            for (MethodInfo methodInfo : Arrays.asList(getterInfo, setterInfo)) {
                if (methodInfo != null) {
                    typeInfo.addMethod(methodInfo.methodName(), methodInfo);
                }
            }
            typeInfo.addProperty(name, new PropertyInfo(getterInfo, setterInfo));
        }
    }

    private void generateGetter(
            ClassWriter instanceWriter,
            Swc4jAstObjectLit objectLit,
            JavaTypeInfo typeInfo,
            InstanceMember getter,
            MethodInfo methodInfo,
            boolean hasValue) throws Swc4jByteCodeCompilerException {
        var cp = instanceWriter.getConstantPool();
        compiler.getMemory().resetCompilationContext(false);
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, instanceWriter);
        int functionRef = cp.addFieldRef(typeInfo.getInternalName(), getter.getFieldName(), getter.type.type());
        if (hasValue) {
            code.aload(0);
            code.getfield(functionRef);
            List<Integer> functionBranches = List.of(code.getCurrentOffset());
            code.ifnonnull(0);
            FieldInfo fieldInfo = typeInfo.getField(getter.name);
            code.aload(0);
            code.getfield(cp.addFieldRef(typeInfo.getInternalName(), fieldInfo.name(), fieldInfo.descriptor()));
            ForwardingUtils.generateReturn(compiler, code, instanceWriter, objectLit, fieldInfo.descriptor(),
                    methodInfo.returnType());
            CodeGeneratorUtils.patchBranches(code, functionBranches);
        }
        code.aload(0);
        code.getfield(functionRef);
        generateAccessorCall(code, instanceWriter, getter, methodInfo);
        MethodGenerationUtils.addMethod(compiler, instanceWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), objectLit);
    }

    /**
     * Generate an instance of an interface that the program declares. The class of the instance has a public field for
     * each member of the literal. An interface with just an index signature can use a map.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param objectLit   the object literal
     * @param targetType  the interface, or the intersection of several interfaces
     * @throws Swc4jByteCodeCompilerException if the literal does not have the members of the interface
     */
    public void generateInstance(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstObjectLit objectLit, GenericTypeInfo.ElementType targetType)
            throws Swc4jByteCodeCompilerException {
        ElementTypes interfaceTypes = ElementTypes.of(targetType);
        for (var part : interfaceTypes.types()) {
            if (!part.isKind(GenericTypeInfo.Kind.RECORD) && !(TypeConversionUtils.isObjectDescriptor(part.type())
                    && ClassHierarchyUtils.isInterface(compiler, TypeConversionUtils.descriptorToInternalName(part.type()))
                    && compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                    TypeConversionUtils.descriptorToInternalName(part.type())) != null)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), objectLit,
                        "An object literal cannot be converted to " + TypeConversionUtils.descriptorToTypeName(part.type()));
            }
        }
        GenericTypeInfo.ElementType mapType = getMapType(interfaceTypes);
        if (mapType != null && !hasFunctionMember(objectLit) && getInterfaceInfos(interfaceTypes).stream()
                .allMatch(type -> getMemberNames(type).isEmpty())) {
            generate(code, classWriter, objectLit, ReturnTypeInfo.of(
                    getSourceCode(), objectLit, mapType.type(), mapType.genericTypeInfo()));
            compiler.getInterfaceAdapterResolver().generateAdaptation(code, classWriter, objectLit, targetType.type());
            return;
        }
        List<InstanceMember> members = getInstanceMembers(objectLit, interfaceTypes, true);
        // The copies of a finally block share the class
        Map<Object, String> classNames = compiler.getMemory().getCompilationContext().getFunctionClassNames();
        List<Object> key = List.of(objectLit, targetType, members.stream()
                .map(member -> List.of(member.getFieldName(), member.type, member.isOptional)).toList());
        String className = classNames.get(key);
        JavaTypeInfo typeInfo = className == null ? generateInstanceClass(classWriter, objectLit, interfaceTypes, members)
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(className);
        classNames.put(key, typeInfo.getInternalName());
        generateInstantiation(code, classWriter, objectLit, interfaceTypes, typeInfo, members);
    }

    /**
     * Generate the class of an object literal that implements interfaces.
     */
    private JavaTypeInfo generateInstanceClass(
            ClassWriter classWriter, Swc4jAstObjectLit objectLit, ElementTypes interfaceTypes, List<InstanceMember> members)
            throws Swc4jByteCodeCompilerException {
        String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        String className = compiler.getMemory().getUniqueClassName(
                (currentClass == null ? "" : currentClass) + "$Object$");
        JavaTypeInfo typeInfo = new JavaTypeInfo(className, "", className);
        typeInfo.setDeclaredInTypeScript(true);
        var mapType = getMapType(interfaceTypes);
        typeInfo.setIndexTypeInfo(mapType == null ? null : mapType.genericTypeInfo());
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(className, typeInfo);
        ClassWriter instanceWriter = new ClassWriter(className, ConstantJavaType.JAVA_LANG_OBJECT);
        instanceWriter.setAccessFlags(INSTANCE_ACCESS_FLAGS);
        for (GenericTypeInfo.ElementType interfaceType : interfaceTypes.types) {
            if (interfaceType.isKind(GenericTypeInfo.Kind.RECORD)) {
                continue;
            }
            String interfaceName = TypeConversionUtils.descriptorToInternalName(interfaceType.type());
            typeInfo.addParentTypeInfo(
                    compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(interfaceName));
            instanceWriter.addInterface(interfaceName);
        }
        // The functions of the literal can use the private members of the class around it
        instanceWriter.joinNest(classWriter);
        Set<String> accessorFieldNames = new HashSet<>();
        for (InstanceMember member : members) {
            if (member.accessorType != null) {
                if (accessorFieldNames.add(member.getFieldName())) {
                    instanceWriter.addField(
                            MethodGenerationUtils.ACC_PUBLIC, member.getFieldName(), member.type.type());
                }
            } else if (typeInfo.getField(member.name) == null) {
                FieldInfo fieldInfo = new FieldInfo(member.getFieldName(), member.type.type(), false,
                        Optional.empty(), MemberAccess.PUBLIC, false, member.type.genericTypeInfo(), null, null);
                typeInfo.addField(member.name, fieldInfo);
                // Only the value tells whether an object has a property that it can get from another object
                boolean isMissing = member.isOptional && members.stream().noneMatch(
                        otherMember -> otherMember.name.equals(member.name) && !otherMember.isOptional);
                instanceWriter.addField(MethodGenerationUtils.ACC_PUBLIC
                                | (isMissing ? MethodGenerationUtils.ACC_SYNTHETIC : 0),
                        fieldInfo.name(), fieldInfo.descriptor());
            }
        }
        CodeBuilder constructorCode = new CodeBuilder();
        constructorCode.aload(0);
        constructorCode.invokespecial(instanceWriter.getConstantPool().addMethodRef(
                ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        constructorCode.returnVoid();
        MethodGenerationUtils.addMethod(compiler, instanceWriter, constructorCode, MethodGenerationUtils.ACC_PUBLIC,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V, objectLit, null);
        compiler.getMemory().pushCompilationContext(false);
        try {
            if (members.stream().noneMatch(member -> "toString".equals(member.name))) {
                CodeBuilder text = new CodeBuilder();
                text.ldc(instanceWriter.getConstantPool().addString("[object Object]"));
                text.areturn();
                MethodGenerationUtils.addMethod(compiler, instanceWriter, text, MethodGenerationUtils.ACC_PUBLIC,
                        "toString", "()Ljava/lang/String;", objectLit, null);
            }
            generateAccessors(instanceWriter, objectLit, typeInfo, members);
            new BridgeMethodProcessor(compiler).generate(
                    instanceWriter, objectLit, false, assertedLiterals.contains(objectLit), typeInfo);
            if (needsMemberOrder(objectLit, typeInfo)) {
                // The object also has the members of the spread object that the interface does not declare
                MethodGenerationUtils.generateIndexedMembers(compiler, instanceWriter, objectLit);
            }
            compiler.getMemory().addByteCode(className, instanceWriter.toByteArray(), objectLit);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), objectLit,
                    "Failed to generate the class of an object literal: " + e.getMessage(), e);
        } finally {
            compiler.getMemory().popCompilationContext();
        }
        return typeInfo;
    }

    /**
     * Create the instance and set its fields in the order of the literal.
     */
    private void generateInstantiation(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstObjectLit objectLit,
            ElementTypes interfaceTypes,
            JavaTypeInfo typeInfo,
            List<InstanceMember> members) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        String className = typeInfo.getInternalName();
        // The functions of a literal see the interface, so they also work for a copy of the object
        GenericTypeInfo.ElementType thisType = interfaceTypes.types.size() == 1 ? interfaceTypes.types.get(0)
                : new GenericTypeInfo.ElementType("L" + className + ";", null);
        boolean hasSpreadElement = needsMemberOrder(objectLit, typeInfo);
        code.newInstance(cp.addClass(className));
        code.dup();
        code.invokespecial(cp.addMethodRef(
                className, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        // The functions of the literal need the instance, too
        int instanceSlot = localVariableTable.allocateTemporary("L" + className + ";");
        code.astore(instanceSlot);
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            List<InstanceMember> propMembers = members.stream().filter(member -> member.prop == prop).toList();
            if (prop instanceof Swc4jAstSpreadElement spreadElement) {
                Set<String> replacedNames = getReplacedNames(objectLit, prop);
                generateSpread(code, classWriter, spreadElement, typeInfo, instanceSlot, propMembers.stream()
                        .filter(propMember -> !replacedNames.contains(propMember.name)).toList(), members);
                continue;
            }
            if (propMembers.isEmpty()) {
                GenericTypeInfo index = typeInfo.getIndexTypeInfo();
                code.aload(instanceSlot);
                ISwc4jAstExpr value;
                if (prop instanceof Swc4jAstKeyValueProp pair) {
                    generateKey(code, classWriter, pair.getKey(), index == null,
                            index == null ? ConstantJavaType.LJAVA_LANG_STRING : index.getKeyType());
                    value = pair.getValue();
                } else {
                    Swc4jAstIdent ident = (Swc4jAstIdent) prop;
                    checkKey(ident, ident.getSym(), ConstantJavaType.LJAVA_LANG_STRING, index.getKeyType());
                    code.ldc(cp.addString(ident.getSym()));
                    value = ident;
                }
                compiler.getExpressionProcessor().generateElement(code, classWriter, value, index == null ? null : index.getElementType());
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "setMember",
                        "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V"));
                continue;
            }
            InstanceMember member = propMembers.get(0);
            if (member.kind == MemberKind.VALUE) {
                generateAccessorRemoval(code, classWriter, className, instanceSlot, member.name, members);
            }
            code.aload(instanceSlot);
            if (member.expr instanceof Swc4jAstFnExpr fnExpr) {
                compiler.getArrowExpressionProcessor().generateMethod(code, classWriter,
                        compiler.getFunctionExpressionProcessor().toArrowExpr(fnExpr), ReturnTypeInfo.of(
                                getSourceCode(), fnExpr, member.type.type(), member.type.genericTypeInfo()),
                        thisType, instanceSlot);
                ValueConversionUtils.convert(
                        compiler, code, classWriter, fnExpr, code.getTopType(), member.type.type());
            } else {
                compiler.getExpressionProcessor().generateValue(code, classWriter, member.expr,
                        member.type.type(), member.type.genericTypeInfo());
            }
            code.putfield(cp.addFieldRef(className, member.getFieldName(), member.type.type()));
            if (hasSpreadElement) {
                code.aload(instanceSlot);
                code.ldc(cp.addString(member.name));
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "addName",
                        "(Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/IndexedValue;Ljava/lang/String;)V"));
            }
        }
        Set<String> checkedNames = new HashSet<>();
        for (InstanceMember member : members) {
            // The type of the spread object does not tell if the object itself has the member
            boolean isUncertain = member.prop instanceof Swc4jAstSpreadElement && !member.isOptional
                    && TypeConversionUtils.isPrimitiveType(member.type.type()) && members.stream().noneMatch(
                    otherMember -> otherMember.name.equals(member.name) && otherMember.presence == Presence.CERTAIN);
            if (isUncertain && checkedNames.add(member.name)) {
                code.aload(instanceSlot);
                code.ldc(cp.addString(member.name));
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "checkMember",
                        "(Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/IndexedValue;Ljava/lang/String;)V"));
            }
        }
        code.aload(instanceSlot);
    }

    /**
     * Generate a key.
     *
     * @return the name for messages
     */
    private String generateKey(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAstPropName key, boolean isUntyped, String keyType)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        ISwc4jAstExpr keyExpr = key instanceof Swc4jAstComputedPropName computedPropName
                ? computedPropName.getExpr() : key instanceof Swc4jAstNumber number ? number : null;
        String name = AstUtils.extractPropertyName(key);
        if (keyExpr == null) {
            checkKey(key, name, ConstantJavaType.LJAVA_LANG_STRING, keyType);
            code.ldc(cp.addString(name));
            return name;
        }
        if (isSymbolExpression(keyExpr)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), key,
                    "Symbol keys are not supported in object literals. "
                            + "Java Map keys must be Objects with proper equals()/hashCode() implementations. "
                            + "JavaScript Symbols have no equivalent in Java. "
                            + "Consider using string keys instead.");
        }
        if (isUntyped) {
            if (name != null) {
                code.ldc(cp.addString(name));
            } else if (ConstantJavaType.LJAVA_LANG_STRING.equals(
                    compiler.getTypeResolver().inferTypeFromExpr(keyExpr))) {
                compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null);
            } else {
                // The keys of an object are strings
                StringApiUtils.convertToString(code, classWriter,
                        compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null));
            }
            return name;
        }
        String actualType = compiler.getTypeResolver().inferTypeFromExpr(keyExpr);
        checkKey(key, name == null ? AstUtils.getSourceText(compiler, keyExpr) : name,
                key instanceof Swc4jAstNumber ? TypeConversionUtils.getWrapperType(actualType) : actualType, keyType);
        compiler.getExpressionProcessor().generateElement(
                code, classWriter, keyExpr, new GenericTypeInfo.ElementType(keyType, null));
        if (name == null && !ConstantJavaType.LJAVA_LANG_STRING.equals(keyType)) {
            code.invokestatic(cp.addMethodRef(
                    OBJECT_API_UTILS, "normalizeKey", "(Ljava/lang/Object;)Ljava/lang/Object;"));
        }
        return name;
    }

    /**
     * Convert the numbers and the members of enums that a spread object copied to an object with a declared type.
     */
    private void generateMemberConversion(
            CodeBuilder code,
            ClassWriter classWriter,
            Map<String, GenericTypeInfo.ElementType> memberTypes,
            Set<String> replacedNames) {
        Map<String, String> types = new LinkedHashMap<>();
        if (memberTypes != null) {
            memberTypes.forEach((name, type) -> {
                if (!replacedNames.contains(name) && (isNumeric(type.type())
                        || ValueConversionUtils.getEnumValueType(compiler, type.type()) != null)) {
                    types.put(name, type.getBoxedType());
                }
            });
        }
        if (types.isEmpty()) {
            return;
        }
        var cp = classWriter.getConstantPool();
        code.dup();
        List<String> names = List.copyOf(types.keySet());
        generateNames(code, classWriter, names);
        CodeGeneratorUtils.loadInt(code, classWriter, types.size());
        CodeGeneratorUtils.newArray(code, classWriter, "Ljava/lang/Class;");
        for (int i = 0; i < names.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            code.ldc(cp.addClass(TypeConversionUtils.toInternalName(types.get(names.get(i)))));
            code.aastore();
        }
        code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "convertMembers",
                "(Ljava/util/Map;[Ljava/lang/String;[Ljava/lang/Class;)V"));
    }

    private void generateNames(CodeBuilder code, ClassWriter classWriter, List<String> names) {
        CodeGeneratorUtils.loadInt(code, classWriter, names.size());
        CodeGeneratorUtils.newArray(code, classWriter, ConstantJavaType.LJAVA_LANG_STRING);
        for (int i = 0; i < names.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            code.ldc(classWriter.getConstantPool().addString(names.get(i)));
            code.aastore();
        }
    }

    private void generateSetter(
            ClassWriter instanceWriter,
            Swc4jAstObjectLit objectLit,
            JavaTypeInfo typeInfo,
            InstanceMember getter,
            InstanceMember setter,
            MethodInfo methodInfo,
            boolean hasValue) throws Swc4jByteCodeCompilerException {
        var cp = instanceWriter.getConstantPool();
        String className = typeInfo.getInternalName();
        String type = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).get(0);
        compiler.getMemory().resetCompilationContext(false);
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, instanceWriter);
        compiler.getMemory().getCompilationContext().getLocalVariableTable().allocateTemporary(type);
        List<Integer> valueBranches = List.of();
        if (setter != null) {
            int functionRef = cp.addFieldRef(className, setter.getFieldName(), setter.type.type());
            if (hasValue) {
                code.aload(0);
                code.getfield(functionRef);
                valueBranches = List.of(code.getCurrentOffset());
                code.ifnull(0);
            }
            code.aload(0);
            code.getfield(functionRef);
            generateAccessorCall(code, instanceWriter, setter, methodInfo);
        }
        if (hasValue) {
            CodeGeneratorUtils.patchBranches(code, valueBranches);
            if (getter != null) {
                code.aload(0);
                code.getfield(cp.addFieldRef(className, getter.getFieldName(), getter.type.type()));
                List<Integer> writableBranches = List.of(code.getCurrentOffset());
                code.ifnull(0);
                BridgeMethodProcessor.generateTypeError(code, instanceWriter, "Cannot set property " + getter.name
                        + " of " + className.replace('/', '.') + " which has only a getter");
                CodeGeneratorUtils.patchBranches(code, writableBranches);
            }
            FieldInfo fieldInfo = typeInfo.getField(setter != null ? setter.name : getter.name);
            code.aload(0);
            CodeGeneratorUtils.loadParameter(code, 1, type);
            ValueConversionUtils.convert(compiler, code, instanceWriter, objectLit, type, fieldInfo.descriptor());
            code.putfield(cp.addFieldRef(className, fieldInfo.name(), fieldInfo.descriptor()));
            code.returnVoid();
        }
        MethodGenerationUtils.addMethod(compiler, instanceWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), objectLit);
    }

    /**
     * Copy the members of a spread object to an instance. The expression is evaluated, and the members are read once, even
     * if the interface has none of them.
     */
    private void generateSpread(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstSpreadElement spreadElement,
            JavaTypeInfo typeInfo,
            int instanceSlot,
            List<InstanceMember> spreadMembers,
            List<InstanceMember> members) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String className = typeInfo.getInternalName();
        int membersSlot = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                .allocateTemporary(ConstantJavaType.LJAVA_UTIL_MAP);
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, spreadElement.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
        code.aload(instanceSlot);
        code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "getSpreadMembers",
                "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/util/Map;"));
        code.astore(membersSlot);
        for (InstanceMember member : spreadMembers) {
            code.aload(membersSlot);
            code.ldc(cp.addString(member.name));
            code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, "containsKey",
                    ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z), 2);
            List<Integer> absentBranches = List.of(code.getCurrentOffset());
            code.ifeq(0);
            generateAccessorRemoval(code, classWriter, className, instanceSlot, member.name, members);
            FieldInfo fieldInfo = typeInfo.getField(member.name);
            code.aload(instanceSlot);
            code.aload(membersSlot);
            code.ldc(cp.addString(member.name));
            code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, ConstantJavaMethod.METHOD_GET,
                    ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 2);
            ValueConversionUtils.convertElement(compiler, code, classWriter, spreadElement, fieldInfo.descriptor());
            code.putfield(cp.addFieldRef(className, fieldInfo.name(), fieldInfo.descriptor()));
            CodeGeneratorUtils.patchBranches(code, absentBranches);
        }
        code.aload(instanceSlot);
        code.aload(membersSlot);
        GenericTypeInfo index = typeInfo.getIndexTypeInfo();
        if (index == null) {
            code.aconst_null();
        } else {
            code.ldc(cp.addClass(TypeConversionUtils.toInternalName(index.getElementType().getBoxedType())));
        }
        code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "addMembers",
                "(Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/IndexedValue;Ljava/util/Map;Ljava/lang/Class;)V"));
    }

    /**
     * Get the members of a literal for an interface in the order in which their values are calculated.
     *
     * @return the members, or null if they do not fit the interface and are not required to do so
     */
    private List<InstanceMember> getInstanceMembers(
            Swc4jAstObjectLit objectLit, ElementTypes interfaceTypes, boolean isRequired)
            throws Swc4jByteCodeCompilerException {
        List<InstanceMember> members = new ArrayList<>();
        String interfaceName = interfaceTypes.getName();
        GenericTypeInfo.ElementType mapType = getMapType(interfaceTypes);
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            if (prop instanceof Swc4jAstSpreadElement spreadElement) {
                if (mapType != null && !checkIndexedSpread(objectLit, spreadElement, interfaceTypes,
                        mapType.genericTypeInfo().getElementType(), isRequired)) {
                    return null;
                }
                addSpreadMembers(spreadElement, interfaceTypes, members);
                continue;
            }
            String name = prop instanceof Swc4jAstKeyValueProp pair
                    ? AstUtils.extractPropertyName(compiler, pair.getKey()) : AstUtils.extractMemberName(prop);
            if (name == null && prop instanceof Swc4jAstKeyValueProp && mapType == null) {
                // Apply the computed entry in source order after creating the declared members.
                continue;
            }
            GenericTypeInfo.ElementType type = name == null ? null : getMemberType(prop, interfaceTypes, name);
            if (type == null && mapType != null) {
                type = mapType.genericTypeInfo().getElementType();
                if (prop instanceof Swc4jAstKeyValueProp || prop instanceof Swc4jAstIdent) {
                    // Index entries must remain deletable even when the initializer uses a constant key.
                    ISwc4jAstExpr value = prop instanceof Swc4jAstKeyValueProp pair ? pair.getValue() : (Swc4jAstIdent) prop;
                    if (!isConvertibleValue(value, type)) {
                        if (!isRequired) {
                            return null;
                        }
                        throw getMismatchException(value, "Property", name, interfaceName, type.type(),
                                compiler.getTypeResolver().inferTypeFromExpr(value));
                    }
                    continue;
                }
            }
            if (type == null || name == null) {
                if (!isRequired) {
                    return null;
                }
                throw new Swc4jByteCodeCompilerException(getSourceCode(), prop, name == null
                        ? "Only properties with constant names are supported in an object literal for the interface "
                        + interfaceName : "The interface " + interfaceName + " has no property " + name);
            }
            InstanceMember member;
            if (prop instanceof Swc4jAstGetterProp getterProp) {
                member = InstanceMember.ofAccessor(prop, name, MemberKind.GETTER, getterProp.getFunction(),
                        toFunctionType(List.of(), type), type);
            } else if (prop instanceof Swc4jAstSetterProp setterProp) {
                member = InstanceMember.ofAccessor(prop, name, MemberKind.SETTER, setterProp.getFunction(),
                        toFunctionType(List.of(type), new GenericTypeInfo.ElementType(
                                ConstantJavaType.ABBR_VOID, null)), type);
            } else {
                member = InstanceMember.of(prop, name, prop instanceof Swc4jAstMethodProp methodProp
                        ? Swc4jAstFnExpr.create(methodProp.getFunction())
                        : prop instanceof Swc4jAstKeyValueProp keyValueProp ? keyValueProp.getValue()
                        : (Swc4jAstIdent) prop, type);
            }
            if (!isRequired && member.accessorType == null && !isConvertibleValue(member.expr, type)) {
                return null;
            }
            members.add(member);
        }
        Set<String> names = new HashSet<>();
        members.stream().filter(member -> member.presence != Presence.OPTIONAL).forEach(member -> names.add(member.name));
        if (assertedLiterals.contains(objectLit)) {
            for (JavaTypeInfo interfaceInfo : getInterfaceInfos(interfaceTypes)) {
                for (String name : getMemberNames(interfaceInfo)) {
                    GenericTypeInfo.ElementType type = compiler.getMemberResolver().findProperty(
                            interfaceInfo.getInternalName(), name) == null || !names.add(name)
                            ? null : getMemberType(objectLit, interfaceTypes, name);
                    if (type != null) {
                        members.add(new InstanceMember(name, MemberKind.VALUE, null, null,
                                new GenericTypeInfo.ElementType(type.getBoxedType(), type.genericTypeInfo()), null, true,
                                Presence.OPTIONAL));
                    }
                }
            }
            return members;
        }
        String missingName = null;
        for (JavaTypeInfo interfaceInfo : getInterfaceInfos(interfaceTypes)) {
            missingName = missingName == null ? findMissingMember(interfaceInfo, names) : missingName;
        }
        if (missingName != null) {
            if (!isRequired) {
                return null;
            }
            String requiredName = missingName;
            throw new Swc4jByteCodeCompilerException(getSourceCode(), objectLit, "The property " + missingName
                    + " of the interface " + interfaceName + (members.stream().anyMatch(
                    member -> member.name.equals(requiredName))
                    ? " can be missing, because it is optional in the spread object" : " is missing"));
        }
        return members;
    }

    private List<JavaTypeInfo> getInterfaceInfos(ElementTypes interfaceTypes) {
        return interfaceTypes.types.stream().filter(type -> !type.isKind(GenericTypeInfo.Kind.RECORD))
                .map(type -> compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(TypeConversionUtils.descriptorToInternalName(type.type()))).toList();
    }

    /**
     * Get the type of the map that has the members of an interface with an index signature.
     *
     * @return the type or null if the interface has no index signature
     */
    private GenericTypeInfo.ElementType getMapType(ElementTypes interfaceTypes) throws Swc4jByteCodeCompilerException {
        MemberResolver resolver = compiler.getMemberResolver();
        for (GenericTypeInfo.ElementType type : interfaceTypes.types) {
            if (type.isKind(GenericTypeInfo.Kind.RECORD)) {
                return type;
            }
            var property = resolver.findProperty(TypeConversionUtils.descriptorToInternalName(type.type()), JavaTypeInfo.INDEX_PROPERTY);
            if (property != null) {
                MethodInfo getter = property.propertyInfo().getter();
                var valueType = getter.getReturnElementType().substitute(resolver.getTypeArguments(type, property.owner()));
                return new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP,
                        GenericTypeInfo.ofRecord(ScoreUtils.parseParameterDescriptors(getter.descriptor()).get(0), valueType));
            }
        }
        return null;
    }

    private boolean needsMemberOrder(Swc4jAstObjectLit literal, JavaTypeInfo typeInfo) {
        return hasSpreadElement(literal) || typeInfo.getIndexTypeInfo() != null
                || typeInfo.getParentTypeInfos().stream().anyMatch(parent -> !compiler.getTypeResolver()
                .getOptionalMembers(new GenericTypeInfo.ElementType("L" + parent.getInternalName() + ";", null)).isEmpty());
    }

    private Set<String> getMemberNames(JavaTypeInfo interfaceInfo) {
        Set<String> names = new LinkedHashSet<>();
        interfaceInfo.getParentTypeInfos().forEach(parentTypeInfo -> names.addAll(getMemberNames(parentTypeInfo)));
        Set<MethodInfo> accessors = Collections.newSetFromMap(new IdentityHashMap<>());
        interfaceInfo.getProperties().forEach((name, propertyInfo) -> {
            names.add(name);
            accessors.add(propertyInfo.getter());
            accessors.add(propertyInfo.setter());
        });
        interfaceInfo.getMethods().forEach((name, methodInfos) -> {
            if (methodInfos.stream().anyMatch(methodInfo -> methodInfo.isAbstract() && !methodInfo.isObjectMethod() && !accessors.contains(methodInfo))) {
                names.add(name);
            }
        });
        names.remove(JavaTypeInfo.INDEX_PROPERTY);
        return names;
    }

    /**
     * Get the type of a property, or the function type of a method with a single overload.
     */
    private GenericTypeInfo.ElementType getMemberType(ISwc4jAst ast, ElementTypes interfaceTypes, String name)
            throws Swc4jByteCodeCompilerException {
        MemberResolver memberResolver = compiler.getMemberResolver();
        List<GenericTypeInfo.ElementType> properties = new ArrayList<>();
        for (GenericTypeInfo.ElementType interfaceType : interfaceTypes.types) {
            String internalName = TypeConversionUtils.descriptorToInternalName(interfaceType.type());
            MemberResolver.ResolvedProperty property = memberResolver.findProperty(internalName, name);
            if (property != null) {
                MethodInfo getter = property.propertyInfo().getter();
                MethodInfo setter = property.propertyInfo().setter();
                GenericTypeInfo.ElementType type = getter != null ? getter.getReturnElementType()
                        : new GenericTypeInfo.ElementType(
                        ScoreUtils.parseParameterDescriptors(setter.descriptor()).get(0),
                        setter.signature().getParameterTypeInfo(0));
                GenericTypeInfo.ElementType memberType =
                        type.substitute(memberResolver.getTypeArguments(interfaceType, property.owner()));
                // The field has the type of the class file, and its content has the type of the type argument
                properties.add(memberType.type().equals(type.type()) ? memberType
                        : new GenericTypeInfo.ElementType(memberType.getBoxedType(), memberType.genericTypeInfo()));
                continue;
            }
            List<MemberResolver.ResolvedMethod> methods = memberResolver.getMethods(internalName, name).stream()
                    .filter(method -> method.methodInfo().isAbstract()).toList();
            if (methods.size() > 1) {
                // A single implementation supplies all signatures. The bridges convert each call.
                ISwc4jAstExpr value = ast instanceof Swc4jAstMethodProp method ? Swc4jAstFnExpr.create(method.getFunction())
                        : ast instanceof Swc4jAstKeyValueProp pair ? pair.getValue()
                        : ast instanceof Swc4jAstIdent id ? id : null;
                if (value != null) {
                    return compiler.getTypeResolver().inferElementType(value);
                }
                if (ast instanceof Swc4jAstSpreadElement spread) {
                    var source = compiler.getTypeResolver().inferElementType(spread.getExpr());
                    var member = compiler.getTypeResolver().getMemberType(source, name);
                    if (member != null && member.isKind(GenericTypeInfo.Kind.FUNCTION)) {
                        return member;
                    }
                    int arity = methods.stream().mapToInt(method -> ScoreUtils.parseParameterDescriptors(
                            method.methodInfo().descriptor()).size()).max().orElse(0);
                    return toFunctionType(Collections.nCopies(arity, GenericTypeInfo.ElementType.OBJECT),
                            GenericTypeInfo.ElementType.OBJECT);
                }
            }
            if (methods.size() == 1) {
                return compiler.getFunctionTypeResolver().getFunctionType(methods.get(0).methodInfo())
                        .substitute(memberResolver.getTypeArguments(interfaceType, methods.get(0).owner()));
            }
        }
        if (properties.isEmpty()) {
            return null;
        }
        // One backing field must satisfy every getter and setter of the intersection.
        return properties.stream().filter(candidate -> properties.stream().allMatch(other ->
                LiteralTypeUtils.isFittingType(compiler, candidate, other))).findFirst().orElse(properties.get(0));
    }

    private Swc4jByteCodeCompilerException getMismatchException(
            ISwc4jAst ast, String kind, String name, String target, String expectedType, String actualType) {
        return new Swc4jByteCodeCompilerException(getSourceCode(), ast,
                kind + " '" + name + "' has type " + TypeConversionUtils.descriptorToTypeName(actualType)
                        + ", but " + target + " requires " + TypeConversionUtils.descriptorToTypeName(expectedType));
    }

    /**
     * Get the names of the members that have a constant name, including the ones that a spread object always has.
     */
    private Set<String> getNames(List<ISwc4jAstPropOrSpread> props) throws Swc4jByteCodeCompilerException {
        Set<String> names = new HashSet<>();
        for (ISwc4jAstPropOrSpread prop : props) {
            String name = AstUtils.extractMemberName(prop);
            if (name != null) {
                names.add(name);
            } else if (prop instanceof Swc4jAstSpreadElement spreadElement) {
                names.addAll(getSpreadNames(spreadElement));
            }
        }
        return names;
    }

    /**
     * Does a spread object have a member of its own. The accessors and the methods of a class belong to the class.
     */
    private Presence getPresence(GenericTypeInfo.ElementType sourceType, String name) {
        TypeResolver typeResolver = compiler.getTypeResolver();
        MemberResolver memberResolver = compiler.getMemberResolver();
        if (isDeclaredType(sourceType.type())) {
            String owner = TypeConversionUtils.descriptorToInternalName(sourceType.type());
            boolean isIndexed = memberResolver.findIndexTypeInfo(owner) != null
                    || memberResolver.findProperty(owner, JavaTypeInfo.INDEX_PROPERTY) != null;
            boolean isDeclared;
            if (ClassHierarchyUtils.isInterface(compiler, owner)) {
                isDeclared = typeResolver.hasMember(sourceType, name);
            } else {
                MemberResolver.ResolvedField field = memberResolver.findField(owner, name);
                isDeclared = field != null && !field.fieldInfo().isStatic()
                        && field.fieldInfo().access() == MemberAccess.PUBLIC;
                if (isDeclared) {
                    return Presence.CERTAIN;
                }
            }
            return !isDeclared ? isIndexed ? Presence.UNKNOWN : Presence.ABSENT
                    : typeResolver.getOptionalMembers(sourceType).contains(name) ? Presence.OPTIONAL : Presence.UNKNOWN;
        }
        Map<String, GenericTypeInfo.ElementType> memberTypes =
                sourceType.genericTypeInfo() == null ? null : sourceType.genericTypeInfo().getMembers();
        if (memberTypes == null || sourceType.isKind(GenericTypeInfo.Kind.UNION) && memberTypes.containsKey(name)) {
            return Presence.UNKNOWN;
        }
        return !memberTypes.containsKey(name) ? Presence.ABSENT
                : typeResolver.getOptionalMembers(sourceType).contains(name) ? Presence.OPTIONAL : Presence.UNKNOWN;
    }

    /**
     * Get the names of the members that follow a member or a spread object. They replace members with the same name, whose
     * values can have another type.
     */
    private Set<String> getReplacedNames(Swc4jAstObjectLit objectLit, ISwc4jAstPropOrSpread prop)
            throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPropOrSpread> props = objectLit.getProps();
        return getNames(props.subList(props.indexOf(prop) + 1, props.size()));
    }

    private Set<String> getSpreadNames(Swc4jAstSpreadElement spreadElement) throws Swc4jByteCodeCompilerException {
        if (AstUtils.stripParentheses(spreadElement.getExpr()) instanceof Swc4jAstObjectLit objectLit) {
            return getNames(objectLit.getProps());
        }
        GenericTypeInfo.ElementType type = compiler.getTypeResolver().inferElementType(spreadElement.getExpr());
        Set<String> names = new HashSet<>();
        if (type.isKind(GenericTypeInfo.Kind.UNION)) {
            return names; // The object only has the members of one of the types
        }
        if (type.genericTypeInfo() != null && type.genericTypeInfo().getMembers() != null) {
            names.addAll(type.genericTypeInfo().getMembers().keySet());
        } else if (type.type() != null && isInstanceType(type.type())) {
            getInterfaceInfos(ElementTypes.of(type)).forEach(
                    interfaceInfo -> names.addAll(getMemberNames(interfaceInfo)));
        }
        names.removeAll(compiler.getTypeResolver().getOptionalMembers(type));
        return names;
    }

    private Swc4jByteCodeCompilerException getUnsupportedException(ISwc4jAstPropOrSpread prop) {
        String message;
        if (prop instanceof Swc4jAstMethodProp) {
            message = "Method properties are not supported in object literals. "
                    + "Object literals compile to LinkedHashMap which cannot store executable methods. "
                    + "Consider using a class with methods instead.";
        } else if (prop instanceof Swc4jAstGetterProp) {
            message = "Getter properties are not supported in object literals. "
                    + "LinkedHashMap cannot implement property descriptors. "
                    + "Consider storing the computed value directly or using a class with getter methods.";
        } else if (prop instanceof Swc4jAstSetterProp) {
            message = "Setter properties are not supported in object literals. "
                    + "LinkedHashMap cannot implement property descriptors. "
                    + "Consider using a class with setter methods instead.";
        } else {
            message = "Unsupported property in an object literal: " + prop.getType().name();
        }
        return new Swc4jByteCodeCompilerException(getSourceCode(), prop, message);
    }

    /**
     * Infer the types of the members of a literal. The type of integers is not known, because the member can get a
     * fraction later.
     *
     * @param objectLit the object literal
     * @return the type information
     */
    public GenericTypeInfo inferTypeInfo(Swc4jAstObjectLit objectLit) {
        TypeResolver typeResolver = compiler.getTypeResolver();
        Map<String, GenericTypeInfo.ElementType> members = new LinkedHashMap<>();
        Set<String> numberNames = new HashSet<>();
        Set<String> optional = new HashSet<>();
        List<GenericTypeInfo.ElementType> parts = new ArrayList<>();
        GenericTypeInfo recordTypeInfo = null;
        boolean isRecord = true;
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            String name = null;
            ISwc4jAstExpr expr = prop instanceof Swc4jAstKeyValueProp keyValueProp ? keyValueProp.getValue()
                    : prop instanceof Swc4jAstIdent ident ? ident
                    : prop instanceof Swc4jAstSpreadElement spreadElement ? spreadElement.getExpr() : null;
            GenericTypeInfo.ElementType type;
            try {
                name = prop instanceof Swc4jAstKeyValueProp keyValueProp
                        ? AstUtils.extractPropertyName(compiler, keyValueProp.getKey())
                        : prop instanceof Swc4jAstIdent ident ? ident.getSym() : null;
                type = expr == null ? GenericTypeInfo.ElementType.OBJECT : typeResolver.inferElementType(expr);
            } catch (Swc4jByteCodeCompilerException e) {
                // The error is reported when the member is generated
                type = GenericTypeInfo.ElementType.OBJECT;
            }
            if (prop instanceof Swc4jAstSpreadElement) {
                GenericTypeInfo typeInfo = type.genericTypeInfo();
                if (typeInfo != null && typeInfo.getVariable() != null) {
                    if (!members.isEmpty()) {
                        parts.add(spreadMembers(members, optional, numberNames));
                        members.clear();
                        optional.clear();
                        numberNames.clear();
                    }
                    parts.add(type);
                    isRecord = false;
                    continue;
                }
                if (typeInfo != null && typeInfo.isRecord()
                        && (recordTypeInfo == null || recordTypeInfo.equals(typeInfo))) {
                    recordTypeInfo = typeInfo;
                    continue;
                }
                isRecord = false;
                Map<String, GenericTypeInfo.ElementType> spread = typeResolver.getMemberTypes(type, false);
                if (!spread.isEmpty() || typeInfo != null && typeInfo.getMembers() != null) {
                    members.putAll(spread);
                    numberNames.removeAll(spread.keySet());
                    optional.removeAll(spread.keySet());
                    optional.addAll(typeResolver.getOptionalMembers(type));
                    optional.retainAll(members.keySet());
                } else {
                    // The members of the other object can replace the ones before it
                    members.clear();
                    numberNames.clear();
                    optional.clear();
                }
                continue;
            }
            if (name == null) {
                // A computed write does not remove any spread properties. For a finite key
                // domain only the listed members can take the new value.
                isRecord = false;
                if (prop instanceof Swc4jAstKeyValueProp pair && pair.getKey() instanceof Swc4jAstComputedPropName computed) {
                    try {
                        var keys = typeResolver.inferElementType(computed.getExpr()).genericTypeInfo();
                        if (keys != null && keys.getLiterals() != null) {
                            for (Object key : keys.getLiterals()) {
                                String property = key.toString();
                                if (members.containsKey(property)) {
                                    members.put(property, typeResolver.getCommonType(members.get(property), type));
                                }
                            }
                        }
                    } catch (Swc4jByteCodeCompilerException ignored) {
                        // Key generation reports the error.
                    }
                }
                continue;
            }
            isRecord &= recordTypeInfo != null && isRecordValue(recordTypeInfo, type);
            boolean isKnown = type.type() != null && !ConstantJavaType.ABBR_VOID.equals(type.type())
                    && !ArithmeticUtils.isUnknown(compiler, type) && (!isNumeric(type.type())
                    || ArithmeticUtils.isFloatingPoint(type.type()));
            members.put(name, isKnown ? new GenericTypeInfo.ElementType(type.getBoxedType(), type.withoutLiterals())
                    : GenericTypeInfo.ElementType.OBJECT);
            numberNames.remove(name);
            optional.remove(name);
            if (!isKnown && isNumeric(type.type())) {
                numberNames.add(name);
            }
        }
        if (!parts.isEmpty()) {
            parts.add(spreadMembers(members, optional, numberNames));
            return GenericTypeInfo.ofIntersection(parts, typeResolver::intersect);
        }
        return recordTypeInfo != null && isRecord ? recordTypeInfo : GenericTypeInfo.ofObject(
                List.of(objectLit, members, optional), () -> members, () -> optional).withNumberNames(numberNames);
    }

    /** Snapshot the literal members between generic spreads in source order. */
    private GenericTypeInfo.ElementType spreadMembers(Map<String, GenericTypeInfo.ElementType> members,
                                                      Set<String> optional, Set<String> numbers) {
        var fields = new LinkedHashMap<>(members);
        var names = Set.copyOf(optional);
        return GenericTypeInfo.ElementType.OBJECT.withTypeInfo(
                GenericTypeInfo.ofObject(fields, () -> fields, () -> names).withNumberNames(Set.copyOf(numbers)));
    }

    /**
     * Check if a value can be stored with a declared type. A value with an unknown type is converted at runtime.
     */
    private boolean isConvertibleValue(ISwc4jAstExpr expr, GenericTypeInfo.ElementType elementType)
            throws Swc4jByteCodeCompilerException {
        String type = elementType.type();
        if (elementType.genericTypeInfo() != null && elementType.genericTypeInfo().getLiterals() != null
                && LiteralUtils.getConstant(compiler, expr) != null) {
            // A constant is only one of the values of the declared type
            return LiteralTypeUtils.isFitting(compiler, expr, elementType);
        }
        // The parameters of a function get their types from the wanted type, so the body is not analyzed without it
        if (compiler.getTypeResolver().isUndefined(expr) || LiteralUtils.isConvertible(compiler, expr, type)
                || compiler.getFunctionTypeResolver().findReference(expr) != null) {
            return true;
        }
        String actualType = compiler.getTypeResolver().inferTypeFromExpr(expr);
        return actualType == null || CodeBuilder.TYPE_NULL.equals(actualType)
                || ArithmeticUtils.isErased(compiler, actualType)
                || TypeResolver.isAssignable(actualType, type)
                || compiler.getMemberResolver().isConvertible(new Argument(expr, actualType), type);
    }

    private boolean isDeclaredType(String type) {
        JavaTypeInfo typeInfo = !TypeConversionUtils.isObjectDescriptor(type) ? null
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(type));
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() && !typeInfo.isEnum();
    }

    private boolean isFunctionMember(
            Map<String, GenericTypeInfo.ElementType> memberTypes, Swc4jAstMethodProp methodProp) {
        GenericTypeInfo.ElementType type = memberTypes.get(AstUtils.extractPropertyName(methodProp.getKey()));
        return type != null && compiler.getFunctionTypeResolver().isFunctionType(type.type());
    }

    /**
     * Check if a literal has the members of an interface that the program declares.
     *
     * @param objectLit the object literal
     * @param type      the type
     * @return true if the literal can become an instance of the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public boolean isInstance(Swc4jAstObjectLit objectLit, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        if (!isInstanceType(type.type())) {
            return false;
        }
        ElementTypes interfaceTypes = ElementTypes.of(type);
        return getInstanceMembers(objectLit, interfaceTypes, false) != null;
    }

    /**
     * Check if an object literal can be generated as an instance of a type.
     *
     * @param type the type descriptor
     * @return true : the type is an interface of the program, false : otherwise
     */
    public boolean isInstanceType(String type) {
        if (!TypeConversionUtils.isObjectDescriptor(type)) {
            return false;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(type));
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() && typeInfo.isInterface();
    }

    private boolean isNumeric(String type) {
        return type != null && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type));
    }

    private boolean isRecordValue(GenericTypeInfo recordTypeInfo, GenericTypeInfo.ElementType type) {
        return ConstantJavaType.LJAVA_LANG_STRING.equals(recordTypeInfo.getKeyType()) && type.type() != null
                && recordTypeInfo.getElementType().getBoxedType().equals(type.getBoxedType())
                && Objects.equals(recordTypeInfo.getElementType().genericTypeInfo(), type.genericTypeInfo());
    }

    private GenericTypeInfo.ElementType toFunctionType(
            List<GenericTypeInfo.ElementType> paramTypes, GenericTypeInfo.ElementType returnType)
            throws Swc4jByteCodeCompilerException {
        return new GenericTypeInfo.ElementType(compiler.getFunctionTypeResolver().getInterfaceDescriptor(
                paramTypes.stream().map(GenericTypeInfo.ElementType::type).toList(), returnType.type(), false),
                GenericTypeInfo.ofFunction(paramTypes, returnType));
    }

    private record ElementTypes(List<GenericTypeInfo.ElementType> types) {
        private static ElementTypes of(GenericTypeInfo.ElementType type) {
            return new ElementTypes(type.isKind(GenericTypeInfo.Kind.INTERSECTION)
                    ? type.genericTypeInfo().getElementTypes() : List.of(type));
        }

        private String getName() {
            return String.join(" & ",
                    types.stream().map(type -> TypeConversionUtils.descriptorToTypeName(type.type())).toList());
        }
    }

    /**
     * The kinds of members of an instance.
     */
    private enum MemberKind {
        GETTER, SETTER, VALUE
    }

    /**
     * The knowledge about a member of a spread object.
     */
    private enum Presence {
        /**
         * The object does not have the member.
         */
        ABSENT,
        /**
         * The object always has the member.
         */
        CERTAIN,
        /**
         * The type of the object says that the member can be missing.
         */
        OPTIONAL,
        /**
         * Only the runtime knows if the object has the member.
         */
        UNKNOWN
    }

    /**
     * A member of an instance.
     *
     * @param name         the name in the interface
     * @param kind         the kind of the member
     * @param prop         the part of the literal that has the member, or null if the literal omits the member
     * @param expr         the value or null for a member of a spread object
     * @param type         the type of the field
     * @param accessorType the type of the property if the field holds the function of an accessor, otherwise null
     * @param isOptional   true if the object only has the member if it has a value
     * @param presence     tells if the part of the literal always has the member
     */
    private record InstanceMember(
            String name,
            MemberKind kind,
            ISwc4jAstPropOrSpread prop,
            ISwc4jAstExpr expr,
            GenericTypeInfo.ElementType type,
            GenericTypeInfo.ElementType accessorType,
            boolean isOptional,
            Presence presence) {
        private static InstanceMember of(
                ISwc4jAstPropOrSpread prop, String name, ISwc4jAstExpr expr, GenericTypeInfo.ElementType type) {
            return new InstanceMember(name, MemberKind.VALUE, prop, expr, type, null, false, Presence.CERTAIN);
        }

        private static InstanceMember ofAccessor(
                ISwc4jAstPropOrSpread prop,
                String name,
                MemberKind kind,
                Swc4jAstFunction function,
                GenericTypeInfo.ElementType functionType,
                GenericTypeInfo.ElementType type) {
            return new InstanceMember(name, kind, prop, Swc4jAstFnExpr.create(function), functionType, type, false,
                    Presence.CERTAIN);
        }

        /**
         * Get the name of the field that holds the value or the function of an accessor.
         */
        private String getFieldName() {
            return kind == MemberKind.VALUE ? JvmNameUtils.encode(name)
                    : JvmNameUtils.getAccessorFieldName(name, kind == MemberKind.GETTER);
        }
    }
}
