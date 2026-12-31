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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.enums.Swc4jAstTsTypeOperatorOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCondExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstOptChainExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsAsExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsIntersectionType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParenthesizedType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeOperator;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.JavaGenericsUtils;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.TypeVariable;
import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.stream.IntStream;

/**
 * Generates the calls of methods, functions and constructors.
 */
public final class CallUtils {
    private CallUtils() {
    }

    /**
     * Add the arguments that a call omits, which are undefined.
     *
     * @param args       the arguments
     * @param methodInfo the method with all parameters
     * @param paramCount the count of its parameters
     * @return the arguments
     */
    public static List<Argument> addOmittedArguments(List<Argument> args, MethodInfo methodInfo, int paramCount) {
        List<Argument> allArgs = new ArrayList<>(args);
        while (allArgs.size() < (methodInfo.isVarArgs() ? paramCount - 1 : paramCount)) {
            allArgs.add(new Argument(Swc4jAstIdent.create("undefined"), Argument.TYPE_UNDEFINED));
        }
        return allArgs;
    }

    /**
     * Find the constructor that matches the arguments.
     *
     * @param compiler    the compiler
     * @param ast         the expression that calls the constructor
     * @param owner       the internal name of the class
     * @param args        the arguments
     * @param isDelegated true if a constructor calls it by super() or this()
     * @return the constructor
     * @throws Swc4jByteCodeCompilerException if no constructor matches or if it is not accessible
     */
    public static MemberResolver.ResolvedMethod findConstructor(
            ByteCodeCompiler compiler, ISwc4jAst ast, String owner, List<Argument> args, boolean isDelegated)
            throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedMethod constructor =
                compiler.getMemberResolver().findConstructor(ast, owner, args, isDelegated);
        if (constructor == null) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Constructor not found: " + getClassName(owner) + " with argument types " + args);
        }
        return constructor;
    }

    /**
     * Find the function that matches the arguments. The functions of the innermost namespace win.
     *
     * @param compiler the compiler
     * @param ast      the expression that calls the function
     * @param name     the name of the function
     * @param args     the arguments
     * @return the function or null if no function matches
     * @throws Swc4jByteCodeCompilerException if the call is ambiguous
     */
    public static MemberResolver.ResolvedMethod findFunction(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        String owner = getFunctionOwner(compiler, name);
        return owner == null ? null : compiler.getMemberResolver().findMethod(ast, owner, name, args, null);
    }

    /**
     * Generate a call whose last argument can be undefined, so that the overload without the parameter calculates the
     * default value.
     */
    private static void generateAlternativeCalls(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            List<Argument> args,
            MemberResolver.ResolvedMethod method,
            Map<Object, GenericTypeInfo.ElementType> typeArguments) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        int lastIndex = paramTypes.size() - 1;
        for (int i = 0; i <= lastIndex; i++) {
            GenericTypeInfo.ElementType paramType = new GenericTypeInfo.ElementType(
                    i == lastIndex ? TypeConversionUtils.getWrapperType(paramTypes.get(i)) : paramTypes.get(i),
                    methodInfo.signature().getParameterTypeInfo(i));
            generateArgument(compiler, code, classWriter, args.get(i).expr(), paramType,
                    paramType.substitute(typeArguments));
        }
        code.dup();
        List<Integer> presentBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.pop();
        generateInvocation(compiler, code, classWriter, ast, new MemberResolver.ResolvedMethod(
                method.owner(), getOverloadWithoutLastParameter(methodInfo), method.isInterface()));
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, presentBranches);
        ValueConversionUtils.convert(compiler, code, classWriter, args.get(lastIndex).expr(),
                TypeConversionUtils.getWrapperType(paramTypes.get(lastIndex)), paramTypes.get(lastIndex));
        generateInvocation(compiler, code, classWriter, ast, method);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Generate an argument.
     *
     * @param compiler     the compiler
     * @param code         the code builder
     * @param classWriter  the class writer
     * @param expr         the argument
     * @param paramType    the type of the parameter in the class file
     * @param declaredType the type of the parameter after the type parameters are replaced
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateArgument(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo.ElementType declaredType) throws Swc4jByteCodeCompilerException {
        if (declaredType.type().equals(paramType.type())) {
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, expr, paramType.type(), declaredType.genericTypeInfo());
        } else {
            // The class file has an object where the source code has the type argument
            compiler.getExpressionProcessor().generateElement(code, classWriter, expr, declaredType);
            // The constraint of a type parameter can be an interface that the class of the argument does not declare
            ValueConversionUtils.convert(
                    compiler, code, classWriter, expr, declaredType.getBoxedType(), paramType.type());
        }
    }

    /**
     * Generate the arguments of a call. An undefined argument selects the default value of its parameter.
     *
     * @param compiler      the compiler
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param passedArgs    the arguments
     * @param method        the method
     * @param typeArguments the types that replace the type parameters
     * @param isSuperCall   true if the call must not run an override
     * @return the method to call, which has additional parameters if the default value of an inner parameter is used
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static MemberResolver.ResolvedMethod generateArguments(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Argument> passedArgs,
            MemberResolver.ResolvedMethod method,
            Map<Object, GenericTypeInfo.ElementType> typeArguments,
            boolean isSuperCall) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<String> declaredParams = method.declaration() == methodInfo ? List.of()
                : ScoreUtils.parseParameterDescriptors(method.declaration().descriptor());
        List<Argument> args = addOmittedArguments(passedArgs, methodInfo, paramTypes.size());
        int fixedCount = paramTypes.size();
        if (methodInfo.isVarArgs()) {
            String arrayType = paramTypes.get(paramTypes.size() - 1);
            Argument lastArg = args.size() == paramTypes.size() ? args.get(args.size() - 1) : null;
            // An argument that fits the array type stands for the whole array
            JavaTypeInfo owner = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(method.owner());
            boolean isArrayPassed = lastArg != null && (lastArg.isNull()
                    ? owner == null || !owner.isDeclaredInTypeScript()
                    : ClassHierarchyUtils.isAssignable(compiler, lastArg.type(), arrayType)
                    || !compiler.getMemberResolver().isConvertible(
                    lastArg.type(), TypeConversionUtils.getArrayElementType(arrayType))
                    && LiteralUtils.isConvertible(compiler, lastArg.expr(), arrayType));
            if (!isArrayPassed) {
                fixedCount--;
            }
        }
        int[] defaultMasks = new int[DefaultMaskUtils.getMaskCount(paramTypes.size())];
        boolean isMasked = false;
        Set<Integer> nullableArgs = new HashSet<>();
        for (int i = 0; i < fixedCount; i++) {
            if (methodInfo.hasMaskedOverload() && isUndefinedPossible(methodInfo, args, i)) {
                nullableArgs.add(i);
            }
        }
        // Whether a variable is undefined is only known at runtime
        int[] maskSlots = nullableArgs.isEmpty() ? null : new int[defaultMasks.length];
        for (int i = 0; maskSlots != null && i < maskSlots.length; i++) {
            maskSlots[i] = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                    .allocateTemporary(ConstantJavaType.ABBR_INTEGER);
            code.iconst(0);
            code.istore(maskSlots[i]);
        }
        for (int i = 0; i < fixedCount; i++) {
            if (args.get(i).expr() == null) {
                // A template tag already has its cached strings on the stack.
                continue;
            }
            GenericTypeInfo.ElementType paramType =
                    new GenericTypeInfo.ElementType(paramTypes.get(i), methodInfo.signature().getParameterTypeInfo(i));
            GenericTypeInfo.ElementType declared = i < declaredParams.size()
                    ? new GenericTypeInfo.ElementType(declaredParams.get(i), method.declaration().signature().getParameterTypeInfo(i))
                    : paramType;
            if (Argument.TYPE_UNDEFINED.equals(args.get(i).type())
                    && methodInfo.signature().defaultParameters().contains(i)) {
                defaultMasks[i / DefaultMaskUtils.MASK_SIZE] |= DefaultMaskUtils.getBit(i);
                isMasked = true;
                CodeGeneratorUtils.loadDefaultValue(code, paramType.type());
            } else if (nullableArgs.contains(i)) {
                generateNullableArgument(compiler, code, classWriter, args.get(i).expr(), paramType,
                        paramType.substitute(typeArguments), maskSlots, i);
                isMasked = true;
            } else {
                generateArgument(compiler, code, classWriter, args.get(i).expr(), paramType,
                        declared.substitute(typeArguments));
            }
        }
        if (fixedCount < paramTypes.size()) {
            GenericTypeInfo arrayTypeInfo = methodInfo.signature().getParameterTypeInfo(fixedCount);
            GenericTypeInfo.ElementType elementType = arrayTypeInfo == null ? null : arrayTypeInfo.getElementType();
            GenericTypeInfo.ElementType componentType = new GenericTypeInfo.ElementType(
                    TypeConversionUtils.getArrayElementType(paramTypes.get(fixedCount)),
                    elementType == null ? null : elementType.genericTypeInfo());
            generateVarArgs(compiler, code, classWriter, args.subList(fixedCount, args.size()), componentType,
                    componentType.substitute(typeArguments));
        }
        if (!isMasked) {
            return method;
        }
        defaultMasks[0] |= isSuperCall ? DefaultMaskUtils.MASK_SUPER : 0;
        return new MemberResolver.ResolvedMethod(method.owner(), generateDefaultMasks(
                code, classWriter, methodInfo, defaultMasks, maskSlots), method.isInterface());
    }

    /**
     * Generate the arguments of a call and the call. A call that never returns ends the reachable code.
     *
     * @param compiler      the compiler
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param ast           the call
     * @param args          the arguments
     * @param method        the method
     * @param typeArguments the types that replace the type parameters
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            List<Argument> args,
            MemberResolver.ResolvedMethod method,
            Map<Object, GenericTypeInfo.ElementType> typeArguments) throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedMethod fullMethod = getFullMethod(compiler, method);
        if (fullMethod != method && IntStream.range(0, args.size()).anyMatch(
                i -> isUndefinedPossible(fullMethod.methodInfo(), args, i))) {
            method = fullMethod;
        }
        int lastIndex = ScoreUtils.parseParameterDescriptors(method.methodInfo().descriptor()).size() - 1;
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(method.owner());
        if (!method.methodInfo().hasMaskedOverload() && args.size() == lastIndex + 1
                && (isUndefinedPossible(method.methodInfo(), args, lastIndex)
                || lastIndex >= 0 && args.get(lastIndex).undefinedOnly()
                && method.methodInfo().signature().nullableDefaults().contains(lastIndex))
                && (typeInfo == null || typeInfo.getCapturedVariables().isEmpty())) {
            generateAlternativeCalls(compiler, code, classWriter, ast, args, method, typeArguments);
        } else {
            MemberResolver.ResolvedMethod invokedMethod =
                    generateArguments(compiler, code, classWriter, args, method, typeArguments, false);
            if (ConstantJavaMethod.METHOD_INIT.equals(method.methodInfo().methodName())) {
                invokedMethod = generateCapturedArguments(compiler, code, classWriter, invokedMethod);
            }
            generateInvocation(compiler, code, classWriter, ast, invokedMethod);
        }
        String actual = method.methodInfo().returnType();
        String declaredType = getReturnType(method, typeArguments).type();
        if (ConstantJavaType.ABBR_VOID.equals(actual) && !declaredType.equals(actual)) {
            code.aconst_null();
        } else if (!declaredType.equals(actual)) {
            ValueConversionUtils.convertElement(compiler, code, classWriter, ast, actual, declaredType);
        }
    }

    /**
     * Pass the variables that a class expression uses to its constructor.
     */
    private static MemberResolver.ResolvedMethod generateCapturedArguments(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, MemberResolver.ResolvedMethod method) {
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(method.owner());
        if (typeInfo == null || typeInfo.getCapturedVariables().isEmpty()) {
            return method;
        }
        StringBuilder types = new StringBuilder();
        for (CapturedVariable capturedVariable : typeInfo.getCapturedVariables()) {
            VariableUtils.resolveCapture(compiler, code, classWriter, capturedVariable.name());
            types.append(capturedVariable.type());
        }
        MethodInfo methodInfo = method.methodInfo();
        return new MemberResolver.ResolvedMethod(method.owner(), new MethodInfo(methodInfo.methodName(),
                methodInfo.descriptor().replace(")", types + ")"), methodInfo.returnType(), false, false, false,
                methodInfo.access()), false);
    }

    /**
     * Load the masks of the undefined arguments, which follow the arguments of a call.
     *
     * @param code         the code
     * @param classWriter  the class writer
     * @param methodInfo   the method
     * @param defaultMasks the bits that are known at compile time
     * @param maskSlots    the slots of the masks with the other bits, or null
     * @return the overload to call
     */
    public static MethodInfo generateDefaultMasks(
            CodeBuilder code, ClassWriter classWriter, MethodInfo methodInfo, int[] defaultMasks, int[] maskSlots) {
        for (int i = 0; i < defaultMasks.length; i++) {
            CodeGeneratorUtils.loadInt(code, classWriter, defaultMasks[i]);
            if (maskSlots != null) {
                code.iload(maskSlots[i]);
                code.ior();
            }
        }
        boolean isConstructor = ConstantJavaMethod.METHOD_INIT.equals(methodInfo.methodName());
        if (isConstructor) {
            code.aconst_null();
        }
        int end = methodInfo.descriptor().indexOf(')');
        return new MethodInfo(DefaultMaskUtils.getMaskedName(methodInfo.methodName()),
                methodInfo.descriptor().substring(0, end) + DefaultMaskUtils.getMaskedParameters(isConstructor,
                        ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).size())
                        + methodInfo.descriptor().substring(end),
                methodInfo.returnType(), methodInfo.isStatic(), false, false, methodInfo.access());
    }

    /**
     * Generate a call of an interface method. The receiver and the arguments are on the stack.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param owner       the internal name of the interface
     * @param name        the method name
     * @param descriptor  the method descriptor
     */
    public static void generateInterfaceCall(
            CodeBuilder code, ClassWriter classWriter, String owner, String name, String descriptor) {
        int slotCount = 1;
        for (String paramType : ScoreUtils.parseParameterDescriptors(descriptor)) {
            slotCount += CodeGeneratorUtils.getSlotSize(paramType);
        }
        code.invokeinterface(classWriter.getConstantPool().addInterfaceMethodRef(owner, name, descriptor), slotCount);
    }

    /**
     * Generate the invocation of a method. The receiver and the arguments are on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the call
     * @param method      the method
     * @throws Swc4jByteCodeCompilerException if the access to the method cannot be generated
     */
    public static void generateInvocation(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            MemberResolver.ResolvedMethod method) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        var cp = classWriter.getConstantPool();
        String owner = method.owner();
        String name = methodInfo.methodName();
        String descriptor = methodInfo.descriptor();
        // The arguments can be on other lines than the call
        LineNumberUtils.setLineNumber(compiler, code, ast);
        if (MemberAccessorUtils.isAccessorNeeded(compiler, classWriter, methodInfo.access(), owner)) {
            MemberAccessorUtils.generateProtectedCall(compiler, code, classWriter, ast, method);
        } else if (methodInfo.isStatic()) {
            code.invokestatic(method.isInterface()
                    ? cp.addInterfaceMethodRef(owner, name, descriptor)
                    : cp.addMethodRef(owner, name, descriptor));
        } else if (ConstantJavaMethod.METHOD_INIT.equals(name)) {
            code.invokespecial(cp.addMethodRef(owner, name, descriptor));
        } else if (method.isInterface()) {
            generateInterfaceCall(code, classWriter, owner, name, descriptor);
        } else {
            code.invokevirtual(cp.addMethodRef(owner, name, descriptor));
        }
    }

    /**
     * Remember in the masks that an argument is undefined.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param maskSlots   the slots of the masks
     * @param index       the index of the parameter
     */
    static void generateMaskBit(CodeBuilder code, ClassWriter classWriter, int[] maskSlots, int index) {
        int maskSlot = maskSlots[index / DefaultMaskUtils.MASK_SIZE];
        code.iload(maskSlot);
        CodeGeneratorUtils.loadInt(code, classWriter, DefaultMaskUtils.getBit(index));
        code.ior();
        code.istore(maskSlot);
    }

    /**
     * Generate an argument that is only known at runtime to be undefined. The mask gets the bit of the parameter then, so
     * that the method uses the default value.
     */
    private static void generateNullableArgument(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo.ElementType declaredType,
            int[] maskSlots,
            int index) throws Swc4jByteCodeCompilerException {
        String type = paramType.getBoxedType();
        generateArgument(compiler, code, classWriter, expr,
                new GenericTypeInfo.ElementType(type, paramType.genericTypeInfo()),
                new GenericTypeInfo.ElementType(declaredType.getBoxedType(), declaredType.genericTypeInfo()));
        code.dup();
        List<Integer> presentBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.pop();
        generateMaskBit(code, classWriter, maskSlots, index);
        CodeGeneratorUtils.loadDefaultValue(code, paramType.type());
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, presentBranches);
        ValueConversionUtils.convert(compiler, code, classWriter, expr, type, paramType.type());
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private static void generateVarArgs(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Argument> args,
            GenericTypeInfo.ElementType componentType,
            GenericTypeInfo.ElementType declaredType) throws Swc4jByteCodeCompilerException {
        CodeGeneratorUtils.loadInt(code, classWriter, args.size());
        CodeGeneratorUtils.newArray(code, classWriter, componentType.type());
        for (int i = 0; i < args.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            generateArgument(compiler, code, classWriter, args.get(i).expr(), componentType, declaredType);
            CodeGeneratorUtils.storeArrayElement(code, componentType.type());
        }
    }

    /**
     * Get the name of a class for messages. The program only knows the JavaScript name of an error class.
     */
    private static String getClassName(String internalName) {
        String errorPackage = "com/caoccao/swc4j/exceptions/Js";
        return internalName.startsWith(errorPackage)
                ? internalName.substring(errorPackage.length()) : internalName.replace('/', '.');
    }

    /**
     * Get the method that an overload for omitted arguments stands for.
     *
     * @param compiler the compiler
     * @param method   the method that the arguments select
     * @return the method with all parameters
     */
    public static MemberResolver.ResolvedMethod getFullMethod(
            ByteCodeCompiler compiler, MemberResolver.ResolvedMethod method) {
        MethodInfo methodInfo = method.methodInfo();
        if (!methodInfo.isDefaultOverload()) {
            return method;
        }
        for (MemberResolver.ResolvedMethod fullMethod : compiler.getMemberResolver()
                .getMethodsByJvmName(method.owner(), methodInfo.methodName())) {
            MethodInfo fullMethodInfo = fullMethod.methodInfo();
            if (fullMethodInfo.descriptor().equals(methodInfo.signature().fullDescriptor())) {
                return new MemberResolver.ResolvedMethod(method.owner(), fullMethodInfo, method.isInterface(), method.declaration());
            }
        }
        return method;
    }

    /**
     * Get the class that has the functions of the innermost namespace that declares the name.
     *
     * @param compiler the compiler
     * @param name     the name of the function
     * @return the internal name of the class or null if there is no such function
     */
    public static String getFunctionOwner(ByteCodeCompiler compiler, String name) {
        var registry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        String packageName = compiler.getMemory().getScopedPackage().getCurrentPackage();
        while (true) {
            boolean isDeclared = registry.getFunctions(packageName).stream()
                    .anyMatch(fnDecl -> name.equals(fnDecl.getIdent().getSym()));
            if (isDeclared) {
                String className = registry.getDummyClassName(packageName);
                return packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
            }
            if (packageName.isEmpty()) {
                return null;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
    }

    /**
     * Get an exception for a call without a matching method.
     *
     * @param compiler the compiler
     * @param ast      the call
     * @param name     the name of the method
     * @param args     the arguments
     * @return the exception
     */
    public static Swc4jByteCodeCompilerException getNotFoundException(
            ByteCodeCompiler compiler, ISwc4jAst ast, String name, List<Argument> args) {
        return new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                "Method not found: " + name + " with argument types " + args);
    }

    /**
     * Get the overload that calculates the default value of the last parameter.
     *
     * @param methodInfo the method with all parameters
     * @return the overload
     */
    static MethodInfo getOverloadWithoutLastParameter(MethodInfo methodInfo) {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        return new MethodInfo(methodInfo.methodName(),
                "(" + String.join("", paramTypes.subList(0, paramTypes.size() - 1)) + ")" + methodInfo.returnType(),
                methodInfo.returnType(), methodInfo.isStatic(), false, false, methodInfo.access());
    }

    /**
     * Get the type of the result of a call.
     *
     * @param method        the method
     * @param typeArguments the types that replace the type parameters
     * @return the type
     */
    public static GenericTypeInfo.ElementType getReturnType(
            MemberResolver.ResolvedMethod method, Map<Object, GenericTypeInfo.ElementType> typeArguments) {
        GenericTypeInfo.ElementType returnType = method.declaration().getReturnElementType();
        GenericTypeInfo.ElementType declaredType = returnType.substitute(typeArguments);
        return declaredType.type().equals(returnType.type()) || ConstantJavaType.ABBR_VOID.equals(declaredType.type())
                ? new GenericTypeInfo.ElementType(returnType.type(), declaredType.genericTypeInfo())
                : new GenericTypeInfo.ElementType(declaredType.getBoxedType(), declaredType.genericTypeInfo());
    }

    /**
     * Get the types that replace the type parameters of a method and its class in a call.
     *
     * @param compiler     the compiler
     * @param receiverType the type of the receiver or null
     * @param method       the method
     * @param typeArgs     the type arguments of the call
     * @param args         the arguments, whose types are used if the call has no type arguments
     * @return the types by type parameter
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static Map<Object, GenericTypeInfo.ElementType> getTypeArguments(
            ByteCodeCompiler compiler,
            GenericTypeInfo.ElementType receiverType,
            MemberResolver.ResolvedMethod method,
            Optional<Swc4jAstTsTypeParamInstantiation> typeArgs,
            List<Argument> args) throws Swc4jByteCodeCompilerException {
        Map<Object, GenericTypeInfo.ElementType> typeArguments = new HashMap<>(receiverType == null
                ? Map.of() : compiler.getMemberResolver().getTypeArguments(receiverType, method.owner()));
        List<?> typeParams = method.declaration().signature().typeParams();
        if (typeArgs.isPresent()) {
            List<GenericTypeInfo.ElementType> types = HeritageUtils.complete(compiler, typeArgs.get(), typeParams,
                    compiler.getTypeResolver().toTypeArguments(typeArgs));
            for (int i = 0; i < types.size(); i++) {
                GenericTypeInfo.ElementType type = types.get(i);
                typeArguments.put(typeParams.get(i), ConstantJavaType.ABBR_VOID.equals(type.type())
                        ? GenericTypeInfo.ElementType.OBJECT : type);
            }
        } else if (!typeParams.isEmpty()) {
            typeArguments.putAll(inferTypeArguments(compiler, typeParams, method.declaration(), args, typeArguments));
        }
        HeritageUtils.checkBounds(compiler, typeParams, typeArguments);
        for (Object typeParam : typeParams) {
            if (typeParam instanceof TypeVariable<?> typeVariable) {
                typeArguments.putIfAbsent(typeVariable, JavaGenericsUtils.getBound(typeVariable));
            }
        }
        return typeArguments;
    }

    /**
     * Check if there is a function with a name in the current namespace or in one of the outer namespaces.
     *
     * @param compiler the compiler
     * @param name     the name of the function
     * @return true if the function is declared
     */
    public static boolean hasFunction(ByteCodeCompiler compiler, String name) {
        return getFunctionOwner(compiler, name) != null;
    }

    /**
     * Get an argument with the type that decides the overload selection. The type of a function literal is not final
     * before the method is known, so only the fact that it is a function is known.
     *
     * @param compiler the compiler
     * @param argExpr  the argument
     * @return the argument
     * @throws Swc4jByteCodeCompilerException if the type cannot be resolved
     */
    public static Argument inferArgument(ByteCodeCompiler compiler, ISwc4jAstExpr argExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(argExpr);
        if (isFunctionLiteral(expr) || compiler.getFunctionTypeResolver().findReference(expr) != null) {
            return new Argument(expr, Argument.TYPE_FUNCTION);
        }
        if (compiler.getTypeResolver().isUndefined(expr)) {
            return new Argument(expr, Argument.TYPE_UNDEFINED);
        }
        GenericTypeInfo.ElementType argument = compiler.getTypeResolver().inferElementType(expr);
        GenericTypeInfo info = argument.genericTypeInfo();
        return new Argument(expr, argument.type() == null ? CodeBuilder.TYPE_NULL : argument.type(),
                info != null && info.isUndefinedOnly() || isVoid(expr));
    }

    private static boolean isFunctionLiteral(ISwc4jAstExpr expr) {
        ISwc4jAstExpr value = AstUtils.stripParentheses(expr);
        return value instanceof Swc4jAstArrowExpr || value instanceof Swc4jAstFnExpr
                || value instanceof Swc4jAstCondExpr condition
                && isFunctionLiteral(condition.getCons()) && isFunctionLiteral(condition.getAlt());
    }

    private static boolean isVoid(ISwc4jAstExpr expr) {
        return expr instanceof Swc4jAstUnaryExpr unary && unary.getOp() == Swc4jAstUnaryOp.Void;
    }

    /**
     * Get the arguments of a call with their types.
     *
     * @param compiler    the compiler
     * @param args        the arguments
     * @param description the kind of the call for messages, e.g. "method calls"
     * @return the arguments
     * @throws Swc4jByteCodeCompilerException if an argument is spread
     */
    public static List<Argument> inferArguments(
            ByteCodeCompiler compiler, List<Swc4jAstExprOrSpread> args, String description)
            throws Swc4jByteCodeCompilerException {
        List<Argument> arguments = new ArrayList<>();
        for (Swc4jAstExprOrSpread arg : args) {
            if (arg.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), arg,
                        "Spread arguments not supported in " + description);
            }
            arguments.add(inferArgument(compiler, arg.getExpr()));
        }
        return arguments;
    }

    /**
     * Infer the type of an argument. The type of a constant is its value, which can be the name of a member.
     */
    private static GenericTypeInfo.ElementType inferLiteralType(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType type = compiler.getTypeResolver().inferElementType(expr);
        Object key = LiteralUtils.getConstant(compiler, expr);
        if (key instanceof String || key instanceof BigDecimal) {
            return type.withTypeInfo(GenericTypeInfo.ofLiterals(Set.of(key)));
        }
        Set<Object> names = new HashSet<>();
        if (AstUtils.stripParentheses(expr) instanceof Swc4jAstArrayLit arrayLit) {
            for (Optional<Swc4jAstExprOrSpread> elem : arrayLit.getElems()) {
                Object name = elem.isEmpty() || elem.get().getSpread().isPresent()
                        ? null : LiteralUtils.getConstant(compiler, elem.get().getExpr());
                if (!(name instanceof String)) {
                    return type;
                }
                names.add(name);
            }
        }
        return names.isEmpty() ? type : type.withTypeInfo(GenericTypeInfo.ofArray(new GenericTypeInfo.ElementType(
                ConstantJavaType.LJAVA_LANG_STRING, GenericTypeInfo.ofLiterals(names))));
    }

    /**
     * Infer type arguments from the arguments of a call. The type of an integer is not used, because the type parameter
     * can stand for a number with a fraction.
     *
     * @param compiler      the compiler
     * @param typeParams    the type parameters
     * @param methodInfo    the method
     * @param args          the arguments
     * @param typeArguments the types of the other type parameters
     * @return the types by type parameter, which does not contain the ones that are not known
     */
    public static Map<Object, GenericTypeInfo.ElementType> inferTypeArguments(
            ByteCodeCompiler compiler,
            List<?> typeParams,
            MethodInfo methodInfo,
            List<Argument> args,
            Map<Object, GenericTypeInfo.ElementType> typeArguments) throws Swc4jByteCodeCompilerException {
        Inference result = new Inference(new HashMap<>(), new HashMap<>());
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        // The types of the parameters of a function come from the other arguments
        for (boolean isFunction : new boolean[]{false, true}) {
            for (int i = 0; i < args.size(); i++) {
                Argument arg = args.get(i);
                int index = Math.min(i, paramTypes.size() - 1);
                GenericTypeInfo paramTypeInfo = index < 0 ? null : methodInfo.signature().getParameterTypeInfo(index);
                if (paramTypeInfo == null || arg.expr() == null || arg.isNull()
                        || Argument.TYPE_FUNCTION.equals(arg.type()) != isFunction) {
                    continue;
                }
                GenericTypeInfo.ElementType paramType =
                        new GenericTypeInfo.ElementType(paramTypes.get(index), paramTypeInfo);
                if (methodInfo.isVarArgs() && index == paramTypes.size() - 1
                        && !TypeConversionUtils.isArrayDescriptor(arg.type()) && paramTypeInfo.getElementType() != null) {
                    paramType = paramTypeInfo.getElementType();
                }
                paramType = paramType.substitute(typeArguments);
                try {
                    if (isFunction) {
                        Map<Object, GenericTypeInfo.ElementType> knownTypes = new HashMap<>(typeArguments);
                        knownTypes.putAll(result.types);
                        GenericTypeInfo.ElementType returnType = compiler.getArrowExpressionProcessor()
                                .inferReturnType(arg.expr(), paramType.substitute(knownTypes));
                        if (returnType == null) {
                            GenericTypeInfo callback = compiler.getFunctionTypeResolver().getFunctionTypeInfo(
                                    compiler.getTypeResolver().inferElementType(arg.expr()));
                            if (callback == null) {
                                continue;
                            }
                            returnType = callback.getReturnType();
                        }
                        GenericTypeInfo functionTypeInfo =
                                compiler.getFunctionTypeResolver().getFunctionTypeInfo(paramType);
                        if (functionTypeInfo != null) {
                            var expression = AstUtils.stripParentheses(arg.expr());
                            var parameters = functionTypeInfo.getParameterTypes();
                            var patterns = expression instanceof Swc4jAstArrowExpr arrow ? arrow.getParams()
                                    : expression instanceof Swc4jAstFnExpr fn ? fn.getFunction().getParams().stream()
                                    .map(param -> param.getPat()).toList() : List.<ISwc4jAstPat>of();
                            for (int j = 0; j < Math.min(parameters.size(), patterns.size()); j++) {
                                    var pat = patterns.get(j);
                                if (compiler.getTypeResolver().getTypeAnn(pat).isPresent()) {
                                    unify(compiler, typeParams, parameters.get(j),
                                            compiler.getTypeResolver().extractParameterElementType(pat), result, false);
                                }
                            }
                            var target = functionTypeInfo.getReturnType();
                            unify(compiler, typeParams, target, applyNumericConstraint(compiler, target, returnType), result, true);
                        } else if (paramType.genericTypeInfo() != null && paramType.genericTypeInfo().getVariable() != null) {
                            unify(compiler, typeParams, paramType, compiler.getTypeResolver().inferElementType(arg.expr()), result, true);
                        }
                    } else {
                        unifyArgument(compiler, typeParams, paramType, arg.expr(), result);
                    }
                } catch (Swc4jByteCodeCompilerException e) {
                    // The error is reported when the argument is generated
                }
            }
        }
        HeritageUtils.applyDefaults(compiler, typeParams, result.types, result.integers);
        return result.types;
    }

    /** Integer arguments are provisional until the other arguments and numeric defaults are known. */
    private record Inference(Map<Object, GenericTypeInfo.ElementType> types,
                             Map<Object, GenericTypeInfo.ElementType> integers) {
    }

    /**
     * Is a type parameter the name of a member, as in {@code K extends keyof T}.
     */
    private static boolean isNameOfMember(Object variable) {
        return variable instanceof Swc4jAstTsTypeParam typeParam && typeParam.getConstraint().isPresent()
                && containsKeyOf(typeParam.getConstraint().get());
    }

    private static boolean containsKeyOf(ISwc4jAstTsType type) {
        return type instanceof Swc4jAstTsParenthesizedType paren ? containsKeyOf(paren.getTypeAnn())
                : type instanceof Swc4jAstTsIntersectionType intersection
                ? intersection.getTypes().stream().anyMatch(CallUtils::containsKeyOf)
                : type instanceof Swc4jAstTsTypeOperator operator && operator.getOp() == Swc4jAstTsTypeOperatorOp.KeyOf;
    }

    /**
     * Can the value of an argument be undefined.
     */
    private static boolean isNullable(Argument arg) {
        if (isVoid(arg.expr())) {
            return true;
        }
        if (arg.isNull() || arg.expr() == null || TypeConversionUtils.isPrimitiveType(arg.type())
                || Argument.TYPE_FUNCTION.equals(arg.type()) || Argument.TYPE_UNDEFINED.equals(arg.type())) {
            return false;
        }
        ISwc4jAstExpr expr = AstUtils.stripParentheses(arg.expr());
        return expr instanceof Swc4jAstIdent || expr instanceof Swc4jAstMemberExpr || expr instanceof Swc4jAstCallExpr
                || expr instanceof Swc4jAstOptChainExpr || expr instanceof Swc4jAstCondExpr
                || expr instanceof Swc4jAstBinExpr || expr instanceof Swc4jAstTsAsExpr;
    }

    /**
     * Can an argument be undefined at runtime although its parameter has a default value for this case.
     */
    private static boolean isUndefinedPossible(MethodInfo methodInfo, List<Argument> args, int index) {
        MethodInfo.Signature signature = methodInfo.signature();
        return index >= 0 && signature.defaultParameters().contains(index) && isNullable(args.get(index))
                && (args.get(index).undefinedOnly() || !signature.nullableDefaults().contains(index) || TypeConversionUtils.isPrimitiveType(
                ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).get(index)));
    }

    private static boolean hasConstraint(GenericTypeInfo.ElementType parameter) {
        return parameter != null && parameter.genericTypeInfo() != null
                && parameter.genericTypeInfo().getVariable() instanceof Swc4jAstTsTypeParam variable
                && variable.getConstraint().isPresent();
    }

    /** Contextualize only literal numeric fields, preserving members beyond the constraint. */
    private static GenericTypeInfo.ElementType applyNumericConstraint(
            ByteCodeCompiler compiler, GenericTypeInfo.ElementType parameter, GenericTypeInfo.ElementType value) {
        return hasConstraint(parameter) ? contextualizeNumbers(compiler, parameter, value, new HashSet<>()) : value;
    }

    private static GenericTypeInfo.ElementType contextualizeNumbers(
            ByteCodeCompiler compiler, GenericTypeInfo.ElementType expected, GenericTypeInfo.ElementType value,
            Set<List<GenericTypeInfo.ElementType>> active) {
        if (value == null || expected == null || expected.genericTypeInfo() == null
                || !active.add(List.of(expected, value))) {
            return value;
        }
        try {
            var constraint = expected.genericTypeInfo();
            var info = value.genericTypeInfo();
            if (value.isKind(GenericTypeInfo.Kind.UNION)) {
                return info.getElementTypes().stream().map(part -> contextualizeNumbers(compiler, expected, part, active))
                        .reduce(compiler.getTypeResolver()::getCommonType).orElse(value);
            }
            if (constraint.isTuple()) {
                return value.withTypeInfo(constraint.forLength(-1));
            }
            if (constraint.isArray() && constraint.getElementType() != null) {
                var item = info == null ? null : info.getElementType();
                var required = constraint.getElementType();
                var converted = item == null && compiler.getMemberResolver().isNumericWidening(
                        ConstantJavaType.ABBR_INTEGER, required.type()) ? required
                        : contextualizeNumbers(compiler, required, item, active);
                return converted == item ? value : value.withTypeInfo(GenericTypeInfo.ofArray(converted));
            }
            if (info == null || info.getMembers() == null) {
                return value;
            }
            var actual = info.getMembers();
            var compared = info.getComparedMembers();
            var members = new HashMap<>(actual);
            var expectedMembers = compiler.getTypeResolver().getMemberTypes(expected, true);
            actual.forEach((name, member) -> {
                var required = constraint.isRecord() ? constraint.getElementType() : expectedMembers.get(name);
                if (required != null && ConstantJavaType.LJAVA_LANG_NUMBER.equals(compared.get(name).type())
                        && compiler.getMemberResolver().isNumericWidening(ConstantJavaType.ABBR_INTEGER, required.type())) {
                    members.put(name, required);
                } else {
                    members.put(name, contextualizeNumbers(compiler, required, member, active));
                }
            });
            return members.equals(actual) ? value : value.withTypeInfo(GenericTypeInfo.ofObject(
                    members, () -> members, info::getOptionalMembers));
        } finally {
            active.remove(List.of(expected, value));
        }
    }

    private static boolean needsElementInference(GenericTypeInfo info, Swc4jAstArrayLit list) {
        if (info == null || info.getVariable() != null || !info.isArray()
                || list.getElems().stream().anyMatch(item -> item.isPresent() && item.get().getSpread().isPresent())) {
            return false;
        }
        var element = info.getElementType();
        return info.isTuple() || element != null && (element.isKind(GenericTypeInfo.Kind.TUPLE)
                || element.genericTypeInfo() != null && element.genericTypeInfo().getVariable() instanceof Swc4jAstTsTypeParam param
                && param.getDefault().isPresent())
                || hasConstraint(element) && list.getElems().stream().allMatch(item -> item.isPresent()
                && AstUtils.stripParentheses(item.get().getExpr()) instanceof Swc4jAstObjectLit);
    }

    /** Match a list literal before inference combines its positions into one element type. */
    private static void unifyArgument(
            ByteCodeCompiler compiler, List<?> typeParams, GenericTypeInfo.ElementType parameter,
            ISwc4jAstExpr expr, Inference result) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo info = parameter.genericTypeInfo();
        var literal = AstUtils.stripParentheses(expr);
        if (literal instanceof Swc4jAstArrayLit list && needsElementInference(info, list)) {
            for (int i = 0; i < list.getElems().size(); i++) {
                var item = list.getElems().get(i);
                GenericTypeInfo.ElementType element = info.getElementType(i);
                if (element != null && item.isPresent()) {
                    unifyArgument(compiler, typeParams, element, item.get().getExpr(), result);
                }
            }
            return;
        }
        var actual = inferLiteralType(compiler, expr);
        if (literal instanceof Swc4jAstArrayLit list && hasConstraint(parameter) && info.isTuple()
                && list.getElems().stream().allMatch(item -> item.isPresent() && item.get().getSpread().isEmpty())
                && info.isPossibleLength(list.getElems().size(), list.getElems().size())) {
            actual = actual.withTypeInfo(info.forLength(list.getElems().size()));
        } else if (literal instanceof Swc4jAstObjectLit || literal instanceof Swc4jAstArrayLit || literal instanceof Swc4jAstCondExpr) {
            actual = applyNumericConstraint(compiler, parameter, actual);
        }
        unify(compiler, typeParams, parameter, actual, result, true);
    }

    private static void unify(
            ByteCodeCompiler compiler,
            List<?> typeParams,
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo.ElementType type,
            Inference result,
            boolean isValue) {
        unify(compiler, typeParams, paramType, type, result, isValue, new HashSet<>());
    }

    private static void unify(
            ByteCodeCompiler compiler,
            List<?> typeParams,
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo.ElementType type,
            Inference result,
            boolean isValue,
            Set<List<GenericTypeInfo.ElementType>> visited) {
        GenericTypeInfo paramTypeInfo = paramType.genericTypeInfo();
        if (paramTypeInfo == null || type.type() == null || ConstantJavaType.ABBR_VOID.equals(type.type())) {
            return;
        }
        Object variable = paramTypeInfo.getVariable();
        if (variable != null) {
            String primitiveType = TypeConversionUtils.getPrimitiveType(type.type());
            // Java has no numbers without a type
            boolean isInteger = TypeConversionUtils.isNumericPrimitive(primitiveType)
                    && !ArithmeticUtils.isFloatingPoint(primitiveType) && !(variable instanceof TypeVariable<?>);
            if (isValue && isInteger && variable instanceof Swc4jAstTsTypeParam param && param.getDefault().isPresent()) {
                result.integers.merge(variable, new GenericTypeInfo.ElementType(type.getBoxedType(), null),
                        (left, right) -> compiler.getMemberResolver().isNumericWidening(left.type(), right.type()) ? right
                                : compiler.getMemberResolver().isNumericWidening(right.type(), left.type()) ? left
                                : new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_INTEGER, null));
            } else if (typeParams.stream().anyMatch(typeParam -> typeParam == variable) && (!(isValue && isInteger) || isNameOfMember(variable))
                    && !ArithmeticUtils.isUnknown(compiler, type)) {
                result.types.merge(variable, new GenericTypeInfo.ElementType(type.getBoxedType(),
                                isNameOfMember(variable) ? type.genericTypeInfo() : type.withoutLiterals()),
                        (type1, type2) -> compiler.getTypeResolver().getCommonType(type1, type2));
            }
            return;
        }
        // A recursive alias can lead back to the same pair through a member, a tuple or a list.
        if (GenericTypeInfo.repeatsObjects(paramType, type, visited) || !visited.add(List.of(paramType, type))) {
            return;
        }
        if (paramTypeInfo.getMembers() != null && !ArithmeticUtils.isUnknown(compiler, type)
                || paramTypeInfo.isRecord() && type.genericTypeInfo() != null && type.genericTypeInfo().getMembers() != null) {
            var compared = type.genericTypeInfo() == null ? null : type.genericTypeInfo().getComparedMembers();
            var members = compared == null ? compiler.getTypeResolver().getMemberTypes(type, true) : compared;
            members.forEach((name, actual) -> {
                var member = paramTypeInfo.isRecord() ? paramTypeInfo.getElementType() : paramTypeInfo.getMembers().get(name);
                if (member != null && member.genericTypeInfo() != null) {
                    boolean integer = ConstantJavaType.LJAVA_LANG_NUMBER.equals(actual.type());
                    unify(compiler, typeParams, member, integer
                            ? new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_INTEGER, null) : actual,
                            result, integer, new HashSet<>(visited));
                }
            });
            return;
        }
        if (paramTypeInfo.getKind() == GenericTypeInfo.Kind.CLASS) {
            unifyClass(compiler, typeParams, paramType, type, result, visited);
            return;
        }
        GenericTypeInfo typeInfo = compiler.getMemberResolver().getCollectionTypeInfo(type);
        if (typeInfo == null) {
            if (paramTypeInfo.isArray() && paramTypeInfo.getElementType() != null
                    && ClassHierarchyUtils.isAssignable(compiler, type.type(), ConstantJavaType.LJAVA_UTIL_LIST)) {
                // A mutable list of integers has no fixed element type. An unknown element is
                // still an argument, so do not cast its values to an unrelated default.
                var item = paramTypeInfo.getElementType().genericTypeInfo();
                if (item != null && item.getVariable() instanceof Swc4jAstTsTypeParam param
                        && param.getDefault().isPresent() && typeParams.contains(param)) {
                    result.types.putIfAbsent(param, GenericTypeInfo.ElementType.OBJECT);
                }
            }
            if (paramTypeInfo.isArray() && TypeConversionUtils.isArrayDescriptor(type.type())) {
                unify(compiler, typeParams, paramTypeInfo.getElementType(), new GenericTypeInfo.ElementType(
                        TypeConversionUtils.getArrayElementType(type.type()), null), result, false, visited);
            }
            return;
        }
        if (paramTypeInfo.isTuple() && typeInfo.isTuple()) {
            for (int i = 0; i < Math.min(paramTypeInfo.getElementTypes().size(), typeInfo.getElementTypes().size()); i++) {
                unify(compiler, typeParams, paramTypeInfo.getElementType(i), typeInfo.getElementType(i), result, false, visited);
            }
            return;
        }
        boolean isContainer = paramTypeInfo.isArray() && typeInfo.isArray() || paramTypeInfo.isRecord() && typeInfo.isRecord();
        if (isContainer && paramTypeInfo.getElementType() != null && typeInfo.getElementType() != null) {
            unify(compiler, typeParams, paramTypeInfo.getElementType(), typeInfo.getElementType(), result, false, visited);
        } else if (paramTypeInfo.getReturnType() != null && typeInfo.getReturnType() != null) {
            unify(compiler, typeParams, paramTypeInfo.getReturnType(), typeInfo.getReturnType(), result, true, visited);
        }
    }

    /**
     * Infer type arguments from an argument for a parameter of a class with type arguments.
     */
    private static void unifyClass(
            ByteCodeCompiler compiler,
            List<?> typeParams,
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo.ElementType type,
            Inference result,
            Set<List<GenericTypeInfo.ElementType>> visited) {
        List<GenericTypeInfo.ElementType> paramTypeArguments = paramType.genericTypeInfo().getElementTypes();
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        List<GenericTypeInfo.ElementType> typeArguments = List.of();
        if (typeInfo != null && typeInfo.isRecord() && paramTypeArguments.size() == 2) {
            typeArguments = List.of(
                    new GenericTypeInfo.ElementType(typeInfo.getKeyType(), null), typeInfo.getElementType());
        } else if (typeInfo != null && typeInfo.isArray() && typeInfo.getElementType() != null
                && paramTypeArguments.size() == 1) {
            typeArguments = List.of(typeInfo.getElementType());
        } else if (TypeConversionUtils.isObjectDescriptor(type.type())
                && TypeConversionUtils.isObjectDescriptor(paramType.type())) {
            // The argument can be an instance of a subclass
            String owner = TypeConversionUtils.descriptorToInternalName(paramType.type());
            Map<Object, GenericTypeInfo.ElementType> types = compiler.getMemberResolver().getTypeArguments(type, owner);
            if (types.isEmpty() && !paramTypeArguments.isEmpty() && !ArithmeticUtils.isUnknown(compiler, type)) {
                // A structural implementation need not mention the interface in its parent list.
                var expected = compiler.getTypeResolver().getMemberTypes(paramType, true);
                var actual = compiler.getTypeResolver().getMemberTypes(type, true);
                expected.forEach((name, member) -> {
                    if (actual.containsKey(name)) {
                        unify(compiler, typeParams, member, actual.get(name), result, false, new HashSet<>(visited));
                    }
                });
                return;
            }
            typeArguments = compiler.getMemberResolver().getTypeParameters(owner).stream()
                    .map(typeParam -> types.getOrDefault(typeParam, GenericTypeInfo.ElementType.OBJECT)).toList();
        }
        for (int i = 0; i < Math.min(paramTypeArguments.size(), typeArguments.size()); i++) {
            unify(compiler, typeParams, paramTypeArguments.get(i), typeArguments.get(i), result, false, visited);
        }
    }
}
