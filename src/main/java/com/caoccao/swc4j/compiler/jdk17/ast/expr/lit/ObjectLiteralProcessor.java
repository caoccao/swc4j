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
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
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

    private void addSpreadMembers(
            Swc4jAstSpreadElement spreadElement, ElementTypes interfaceTypes, List<InstanceMember> members)
            throws Swc4jByteCodeCompilerException {
        checkSpreadExpression(spreadElement, null);
        TypeResolver typeResolver = compiler.getTypeResolver();
        GenericTypeInfo.ElementType sourceType = typeResolver.inferElementType(spreadElement.getExpr());
        for (JavaTypeInfo interfaceInfo : getInterfaceInfos(interfaceTypes)) {
            for (String name : getMemberNames(interfaceInfo)) {
                boolean isKnown = isDeclaredType(sourceType.type())
                        || sourceType.genericTypeInfo() != null && sourceType.genericTypeInfo().getMembers() != null;
                // The members of other objects are only known at runtime
                if (!isKnown || typeResolver.getMemberType(sourceType, name) != null) {
                    boolean isOptional = compiler.getTypeResolver().getOptionalMembers(new GenericTypeInfo.ElementType(
                            "L" + interfaceInfo.getInternalName() + ";", null)).contains(name);
                    members.add(new InstanceMember(name, name, null, spreadElement,
                            getMemberType(spreadElement, interfaceTypes, name), null, isOptional));
                }
            }
        }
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
     * Check that an object can be spread. The members of a list or a string are not supported.
     */
    private void checkSpreadExpression(Swc4jAstSpreadElement spreadElement, GenericTypeInfo genericTypeInfo)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getTypeResolver().inferTypeFromExpr(spreadElement.getExpr());
        if (type != null && !ArithmeticUtils.isErased(compiler, type)
                && !ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP)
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
            if (getter != null && !typeInfo.isOptionalMethod(getter) && !names.contains(entry.getKey())) {
                return entry.getKey();
            }
        }
        for (Map.Entry<String, List<MethodInfo>> entry : typeInfo.getMethods().entrySet()) {
            if (!names.contains(entry.getKey()) && entry.getValue().stream().anyMatch(methodInfo ->
                    methodInfo.isAbstract() && !accessors.contains(methodInfo)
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
        GenericTypeInfo genericTypeInfo = targetTypeInfo == null || !targetTypeInfo.isRecord() ? null : targetTypeInfo;
        String keyType = genericTypeInfo == null
                ? ConstantJavaType.LJAVA_LANG_STRING : genericTypeInfo.getKeyType();
        GenericTypeInfo.ElementType recordValueType = genericTypeInfo == null ? null : genericTypeInfo.getElementType();
        code.newInstance(cp.addClass(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP));
        code.dup();
        code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            if (prop instanceof Swc4jAstSpreadElement spreadElement) {
                checkSpreadExpression(spreadElement, genericTypeInfo);
                code.dup();
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, spreadElement.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
                // An object without declared keys has the keys of the record that it is a copy of
                GenericTypeInfo literalTypeInfo = targetTypeInfo != null ? genericTypeInfo : inferTypeInfo(objectLit);
                String copiedKeyType = literalTypeInfo == null || !literalTypeInfo.isRecord()
                        ? ConstantJavaType.LJAVA_LANG_STRING : literalTypeInfo.getKeyType();
                code.ldc(cp.addClass(TypeConversionUtils.toInternalName(
                        TypeConversionUtils.getWrapperType(copiedKeyType))));
                code.invokestatic(cp.addMethodRef(
                        OBJECT_API_UTILS, "copyMembers", "(Ljava/util/Map;Ljava/lang/Object;Ljava/lang/Class;)V"));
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
     * Generate the getters and the setters of the literal, which call the functions in the fields.
     */
    private void generateAccessors(
            ClassWriter instanceWriter, Swc4jAstObjectLit objectLit, JavaTypeInfo typeInfo, List<InstanceMember> members)
            throws Swc4jByteCodeCompilerException {
        var cp = instanceWriter.getConstantPool();
        for (InstanceMember member : members) {
            if (member.accessorType == null) {
                continue;
            }
            boolean isGetter = member.fieldName.startsWith(JvmNameUtils.GETTER_PREFIX);
            String type = member.accessorType.type();
            // The method has the name of the interface, which can differ from the usual one
            String methodName = typeInfo.getParentTypeInfos().stream().map(parentTypeInfo ->
                            compiler.getMemberResolver().findProperty(parentTypeInfo.getInternalName(), member.name))
                    .filter(Objects::nonNull).map(property -> isGetter
                            ? property.propertyInfo().getter() : property.propertyInfo().setter())
                    .filter(Objects::nonNull).map(MethodInfo::methodName).findFirst()
                    .orElseGet(() -> isGetter
                            ? JvmNameUtils.getGetterName(member.name, ConstantJavaType.ABBR_BOOLEAN.equals(type))
                            : JvmNameUtils.getSetterName(member.name));
            MethodInfo methodInfo = new MethodInfo(methodName, isGetter ? "()" + type : "(" + type + ")V",
                    isGetter ? type : ConstantJavaType.ABBR_VOID, false, false);
            typeInfo.addMethod(methodName, methodInfo);
            typeInfo.addProperty(member.name, new PropertyInfo(isGetter ? methodInfo : null, isGetter ? null : methodInfo));
            compiler.getMemory().resetCompilationContext(false);
            CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, instanceWriter);
            code.aload(0);
            FieldInfo fieldInfo = typeInfo.getField(member.fieldName);
            code.getfield(cp.addFieldRef(typeInfo.getInternalName(), fieldInfo.name(), fieldInfo.descriptor()));
            if (!isGetter) {
                CodeGeneratorUtils.loadParameter(code, compiler.getMemory().getCompilationContext()
                        .getLocalVariableTable().allocateTemporary(type), type);
            }
            var samInfo = compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(
                    TypeConversionUtils.descriptorToInternalName(fieldInfo.descriptor()));
            CallUtils.generateInterfaceCall(code, instanceWriter,
                    TypeConversionUtils.descriptorToInternalName(fieldInfo.descriptor()),
                    samInfo.methodName(), samInfo.methodDescriptor());
            CodeGeneratorUtils.generateReturn(
                    code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
            MethodGenerationUtils.addMethod(compiler, instanceWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                    methodName, methodInfo.descriptor(), objectLit);
        }
    }

    /**
     * Generate an instance of an interface that the program declares. The class of the instance has a public field for
     * each member of the literal. The instance of an interface with an index signature stands for a map.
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
        GenericTypeInfo.ElementType mapType = getMapType(interfaceTypes);
        if (mapType != null) {
            generate(code, classWriter, objectLit, ReturnTypeInfo.of(
                    getSourceCode(), objectLit, mapType.type(), mapType.genericTypeInfo()));
            compiler.getInterfaceAdapterResolver().generateAdaptation(code, classWriter, objectLit, targetType.type());
            return;
        }
        List<InstanceMember> members = getInstanceMembers(objectLit, interfaceTypes, true);
        // The copies of a finally block share the class
        Map<Object, String> classNames = compiler.getMemory().getCompilationContext().getFunctionClassNames();
        List<Object> key = List.of(objectLit, targetType, members.stream()
                .map(member -> List.of(member.fieldName, member.type, member.isOptional)).toList());
        String className = classNames.get(key);
        JavaTypeInfo typeInfo = className == null ? generateInstanceClass(classWriter, objectLit, interfaceTypes, members)
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(className);
        classNames.put(key, typeInfo.getInternalName());
        generateInstantiation(code, classWriter, typeInfo, members);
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
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(className, typeInfo);
        ClassWriter instanceWriter = new ClassWriter(className, ConstantJavaType.JAVA_LANG_OBJECT);
        instanceWriter.setAccessFlags(INSTANCE_ACCESS_FLAGS);
        for (GenericTypeInfo.ElementType interfaceType : interfaceTypes.types) {
            String interfaceName = TypeConversionUtils.descriptorToInternalName(interfaceType.type());
            typeInfo.addParentTypeInfo(
                    compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(interfaceName));
            instanceWriter.addInterface(interfaceName);
        }
        // The functions of the literal can use the private members of the class around it
        instanceWriter.joinNest(classWriter);
        for (InstanceMember member : members) {
            if (typeInfo.getField(member.fieldName) == null) {
                FieldInfo fieldInfo = new FieldInfo(JvmNameUtils.encode(member.fieldName), member.type.type(), false,
                        Optional.empty(), MemberAccess.PUBLIC, false, member.type.genericTypeInfo(), null, null);
                typeInfo.addField(member.fieldName, fieldInfo);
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
            generateAccessors(instanceWriter, objectLit, typeInfo, members);
            new BridgeMethodProcessor(compiler).generate(
                    instanceWriter, objectLit, false, assertedLiterals.contains(objectLit), typeInfo);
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
            CodeBuilder code, ClassWriter classWriter, JavaTypeInfo typeInfo, List<InstanceMember> members)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        String className = typeInfo.getInternalName();
        code.newInstance(cp.addClass(className));
        code.dup();
        code.invokespecial(cp.addMethodRef(
                className, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        // The functions of the literal need the instance, too
        int instanceSlot = localVariableTable.allocateTemporary("L" + className + ";");
        code.astore(instanceSlot);
        Map<Swc4jAstSpreadElement, Integer> spreadSlots = new IdentityHashMap<>();
        for (InstanceMember member : members) {
            if (member.expr == null && member.spreadElement == null) {
                // An asserted literal does not have the member yet
                continue;
            }
            FieldInfo fieldInfo = typeInfo.getField(member.fieldName);
            int fieldRef = cp.addFieldRef(className, fieldInfo.name(), fieldInfo.descriptor());
            List<Integer> endBranches = List.of();
            if (member.spreadElement != null) {
                Integer spreadSlot = spreadSlots.get(member.spreadElement);
                if (spreadSlot == null) {
                    spreadSlot = localVariableTable.allocateTemporary(ConstantJavaType.LJAVA_LANG_OBJECT);
                    spreadSlots.put(member.spreadElement, spreadSlot);
                    compiler.getExpressionProcessor().generateValue(
                            code, classWriter, member.spreadElement.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
                    code.astore(spreadSlot);
                }
                code.aload(spreadSlot);
                code.ldc(cp.addString(member.name));
                code.invokestatic(cp.addMethodRef(
                        OBJECT_API_UTILS, "hasSpreadMember", "(Ljava/lang/Object;Ljava/lang/String;)Z"));
                endBranches = List.of(code.getCurrentOffset());
                code.ifeq(0);
                code.aload(instanceSlot);
                code.aload(spreadSlot);
                code.ldc(cp.addString(member.name));
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "getMember",
                        "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"));
                ValueConversionUtils.convertElement(
                        compiler, code, classWriter, member.spreadElement, fieldInfo.descriptor());
            } else {
                code.aload(instanceSlot);
                if (member.expr instanceof Swc4jAstFnExpr fnExpr) {
                    compiler.getArrowExpressionProcessor().generateMethod(code, classWriter,
                            compiler.getFunctionExpressionProcessor().toArrowExpr(fnExpr), ReturnTypeInfo.of(
                                    getSourceCode(), fnExpr, member.type.type(), member.type.genericTypeInfo()),
                            className, instanceSlot);
                    ValueConversionUtils.convert(
                            compiler, code, classWriter, fnExpr, code.getTopType(), fieldInfo.descriptor());
                } else {
                    compiler.getExpressionProcessor().generateValue(code, classWriter, member.expr,
                            fieldInfo.descriptor(), member.type.genericTypeInfo());
                }
            }
            code.putfield(fieldRef);
            CodeGeneratorUtils.patchBranches(code, endBranches);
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
        return name;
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
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            if (prop instanceof Swc4jAstSpreadElement spreadElement) {
                addSpreadMembers(spreadElement, interfaceTypes, members);
                continue;
            }
            String name = AstUtils.extractMemberName(prop);
            GenericTypeInfo.ElementType type = name == null ? null : getMemberType(prop, interfaceTypes, name);
            if (type == null) {
                if (!isRequired) {
                    return null;
                }
                throw new Swc4jByteCodeCompilerException(getSourceCode(), prop, name == null
                        ? "Only properties with constant names are supported in an object literal for the interface "
                        + interfaceName : "The interface " + interfaceName + " has no property " + name);
            }
            InstanceMember member;
            if (prop instanceof Swc4jAstGetterProp getterProp) {
                member = InstanceMember.ofAccessor(JvmNameUtils.GETTER_PREFIX, name, getterProp.getFunction(),
                        toFunctionType(List.of(), type), type);
            } else if (prop instanceof Swc4jAstSetterProp setterProp) {
                member = InstanceMember.ofAccessor(JvmNameUtils.SETTER_PREFIX, name, setterProp.getFunction(),
                        toFunctionType(List.of(type), new GenericTypeInfo.ElementType(
                                ConstantJavaType.ABBR_VOID, null)), type);
            } else {
                member = InstanceMember.of(name, prop instanceof Swc4jAstMethodProp methodProp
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
        members.forEach(member -> names.add(member.name));
        if (assertedLiterals.contains(objectLit)) {
            for (JavaTypeInfo interfaceInfo : getInterfaceInfos(interfaceTypes)) {
                for (String name : getMemberNames(interfaceInfo)) {
                    GenericTypeInfo.ElementType type = compiler.getMemberResolver().findProperty(
                            interfaceInfo.getInternalName(), name) == null || !names.add(name)
                            ? null : getMemberType(objectLit, interfaceTypes, name);
                    if (type != null) {
                        members.add(new InstanceMember(name, name, null, null, new GenericTypeInfo.ElementType(
                                type.getBoxedType(), type.genericTypeInfo()), null, true));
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
            throw new Swc4jByteCodeCompilerException(getSourceCode(), objectLit,
                    "The property " + missingName + " of the interface " + interfaceName + " is missing");
        }
        return members;
    }

    private List<JavaTypeInfo> getInterfaceInfos(ElementTypes interfaceTypes) {
        return interfaceTypes.types.stream().map(type -> compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(TypeConversionUtils.descriptorToInternalName(type.type()))).toList();
    }

    /**
     * Get the type of the map that has the members of an interface with an index signature.
     *
     * @return the type or null if the interface has no index signature
     */
    private GenericTypeInfo.ElementType getMapType(ElementTypes interfaceTypes) throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedProperty indexProperty = null;
        for (GenericTypeInfo.ElementType type : interfaceTypes.types) {
            indexProperty = indexProperty != null ? indexProperty : compiler.getMemberResolver().findProperty(
                    TypeConversionUtils.descriptorToInternalName(type.type()), JavaTypeInfo.INDEX_PROPERTY);
        }
        if (indexProperty == null) {
            return null;
        }
        MethodInfo getter = indexProperty.propertyInfo().getter();
        Map<String, GenericTypeInfo.ElementType> memberTypes = new LinkedHashMap<>();
        for (JavaTypeInfo interfaceInfo : getInterfaceInfos(interfaceTypes)) {
            for (String name : getMemberNames(interfaceInfo)) {
                if (!JavaTypeInfo.INDEX_PROPERTY.equals(name)) {
                    memberTypes.put(name, getMemberType(null, interfaceTypes, name));
                }
            }
        }
        return new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP, memberTypes.isEmpty()
                ? GenericTypeInfo.ofRecord(ScoreUtils.parseParameterDescriptors(getter.descriptor()).get(0),
                getter.getReturnElementType()) : GenericTypeInfo.ofObject(memberTypes, () -> memberTypes));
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
            if (methodInfos.stream().anyMatch(methodInfo -> methodInfo.isAbstract() && !accessors.contains(methodInfo))) {
                names.add(name);
            }
        });
        return names;
    }

    /**
     * Get the type of a property, or the function type of a method with a single overload.
     */
    private GenericTypeInfo.ElementType getMemberType(ISwc4jAst ast, ElementTypes interfaceTypes, String name)
            throws Swc4jByteCodeCompilerException {
        MemberResolver memberResolver = compiler.getMemberResolver();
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
                return memberType.type().equals(type.type()) ? memberType
                        : new GenericTypeInfo.ElementType(memberType.getBoxedType(), memberType.genericTypeInfo());
            }
            List<MemberResolver.ResolvedMethod> methods = memberResolver.getMethods(internalName, name).stream()
                    .filter(method -> method.methodInfo().isAbstract()).toList();
            if (methods.size() == 1) {
                return compiler.getFunctionTypeResolver().getFunctionType(methods.get(0).methodInfo())
                        .substitute(memberResolver.getTypeArguments(interfaceType, methods.get(0).owner()));
            }
        }
        return null;
    }

    private Swc4jByteCodeCompilerException getMismatchException(
            ISwc4jAst ast, String kind, String name, String target, String expectedType, String actualType) {
        return new Swc4jByteCodeCompilerException(getSourceCode(), ast,
                kind + " '" + name + "' has type " + TypeConversionUtils.descriptorToTypeName(actualType)
                        + ", but " + target + " requires " + TypeConversionUtils.descriptorToTypeName(expectedType));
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
        GenericTypeInfo recordTypeInfo = null;
        boolean isRecord = true;
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            String name = prop instanceof Swc4jAstKeyValueProp keyValueProp
                    ? AstUtils.extractPropertyName(keyValueProp.getKey())
                    : prop instanceof Swc4jAstIdent ident ? ident.getSym() : null;
            ISwc4jAstExpr expr = prop instanceof Swc4jAstKeyValueProp keyValueProp ? keyValueProp.getValue()
                    : prop instanceof Swc4jAstIdent ident ? ident
                    : prop instanceof Swc4jAstSpreadElement spreadElement ? spreadElement.getExpr() : null;
            GenericTypeInfo.ElementType type;
            try {
                type = expr == null ? GenericTypeInfo.ElementType.OBJECT : typeResolver.inferElementType(expr);
            } catch (Swc4jByteCodeCompilerException | PendingTypeException e) {
                // The error is reported when the member is generated
                type = GenericTypeInfo.ElementType.OBJECT;
            }
            if (prop instanceof Swc4jAstSpreadElement) {
                GenericTypeInfo typeInfo = type.genericTypeInfo();
                if (typeInfo != null && typeInfo.isRecord()
                        && (recordTypeInfo == null || recordTypeInfo.equals(typeInfo))) {
                    recordTypeInfo = typeInfo;
                    continue;
                }
                isRecord = false;
                if (typeInfo != null && typeInfo.getMembers() != null) {
                    members.putAll(typeInfo.getMembers());
                } else {
                    // The members of the other object can replace the ones before it
                    members.clear();
                }
                continue;
            }
            if (name == null) {
                // The calculated key can replace any of the members before it
                isRecord = false;
                members.clear();
                continue;
            }
            isRecord &= recordTypeInfo != null && isRecordValue(recordTypeInfo, type);
            boolean isKnown = type.type() != null && !ConstantJavaType.ABBR_VOID.equals(type.type())
                    && !ArithmeticUtils.isUnknown(compiler, type) && (!isNumeric(type.type())
                    || ArithmeticUtils.isFloatingPoint(type.type()));
            members.put(name, isKnown ? new GenericTypeInfo.ElementType(type.getBoxedType(), type.withoutLiterals())
                    : GenericTypeInfo.ElementType.OBJECT);
        }
        return recordTypeInfo != null && isRecord ? recordTypeInfo : GenericTypeInfo.ofObject(
                List.of(objectLit, members), () -> members);
    }

    /**
     * Check if a value can be stored with a declared type. A value with an unknown type is converted at runtime.
     */
    private boolean isConvertibleValue(ISwc4jAstExpr expr, GenericTypeInfo.ElementType elementType)
            throws Swc4jByteCodeCompilerException {
        String type = elementType.type();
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
        return getMapType(interfaceTypes) != null || getInstanceMembers(objectLit, interfaceTypes, false) != null;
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
     * A member of an instance.
     *
     * @param name          the name in the interface
     * @param fieldName     the name of the field that holds the value or the function of an accessor
     * @param expr          the value or null for a member of a spread object
     * @param spreadElement the spread object that can have the member or null
     * @param type          the type of the field
     * @param accessorType  the type of the property if the field holds the function of an accessor, otherwise null
     * @param isOptional    true if the object only has the member if it has a value
     */
    private record InstanceMember(
            String name,
            String fieldName,
            ISwc4jAstExpr expr,
            Swc4jAstSpreadElement spreadElement,
            GenericTypeInfo.ElementType type,
            GenericTypeInfo.ElementType accessorType,
            boolean isOptional) {
        private static InstanceMember of(String name, ISwc4jAstExpr expr, GenericTypeInfo.ElementType type) {
            return new InstanceMember(name, name, expr, null, type, null, false);
        }

        private static InstanceMember ofAccessor(
                String prefix,
                String name,
                Swc4jAstFunction function,
                GenericTypeInfo.ElementType functionType,
                GenericTypeInfo.ElementType type) {
            return new InstanceMember(
                    name, prefix + name, Swc4jAstFnExpr.create(function), null, functionType, type, false);
        }
    }
}
